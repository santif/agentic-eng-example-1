//! Deterministic clock trait, timezone conversion helpers, and optional NATS KV adjustable clock.

use std::sync::{Arc, RwLock};

use chrono::{DateTime, LocalResult, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

/// Pure UTC clock port.
pub trait Clock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
}

/// Truncates a UTC timestamp down to whole seconds (subsecond nanoseconds = 0),
/// matching wire RFC 3339 whole-second timestamps (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn truncate_to_seconds(dt: DateTime<Utc>) -> DateTime<Utc> {
    DateTime::from_timestamp(dt.timestamp(), 0).unwrap_or(dt)
}

/// Real wall-clock UTC time source truncated to whole seconds (used in production).
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        truncate_to_seconds(Utc::now())
    }
}

/// Fixed constant UTC clock for deterministic tests.
#[derive(Debug, Clone, Copy)]
pub struct FixedClock(pub DateTime<Utc>);

impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        self.0
    }
}

/// Thread-safe mutable UTC clock for tests and local harnesses.
#[derive(Debug, Clone)]
pub struct ManualClock {
    inner: Arc<RwLock<DateTime<Utc>>>,
}

impl ManualClock {
    pub fn new(initial: DateTime<Utc>) -> Self {
        Self {
            inner: Arc::new(RwLock::new(initial)),
        }
    }

    pub fn set(&self, at: DateTime<Utc>) {
        if let Ok(mut guard) = self.inner.write() {
            *guard = at;
        }
    }

    pub fn advance_seconds(&self, seconds: i64) -> DateTime<Utc> {
        let mut guard = self.inner.write().expect("manual clock lock poisoned");
        *guard += chrono::Duration::seconds(seconds);
        *guard
    }
}

impl Clock for ManualClock {
    fn now(&self) -> DateTime<Utc> {
        *self.inner.read().expect("manual clock lock poisoned")
    }
}

/// Shared clock state stored in the adjustable clock KV bucket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
pub enum ClockState {
    Live,
    Frozen { at: DateTime<Utc> },
    Offset { offset_seconds: i64 },
}

impl ClockState {
    pub fn resolve(&self, real_now: DateTime<Utc>) -> DateTime<Utc> {
        let resolved = match self {
            Self::Live => real_now,
            Self::Frozen { at } => *at,
            Self::Offset { offset_seconds } => {
                real_now + chrono::Duration::seconds(*offset_seconds)
            }
        };
        truncate_to_seconds(resolved)
    }
}

/// Type-erased runtime clock handle supporting both real and adjustable modes.
#[derive(Clone)]
pub struct DynClock(Arc<dyn Clock>);

impl DynClock {
    pub fn new<C: Clock + 'static>(clock: C) -> Self {
        Self(Arc::new(clock))
    }

    pub fn system() -> Self {
        Self::new(SystemClock)
    }

    pub fn fixed(at: DateTime<Utc>) -> Self {
        Self::new(FixedClock(at))
    }
}

impl Clock for DynClock {
    fn now(&self) -> DateTime<Utc> {
        self.0.now()
    }
}

/// Converts a local calendar date and wall clock time in `tz` to UTC.
/// Handles spring-forward gaps and fall-back overlaps deterministically (earliest instant).
pub fn local_wall_time_to_utc(tz: Tz, date: NaiveDate, hour: u32, minute: u32) -> DateTime<Utc> {
    let naive_time = NaiveTime::from_hms_opt(hour, minute, 0).expect("valid hour/minute");
    let naive = date.and_time(naive_time);
    match tz.from_local_datetime(&naive) {
        LocalResult::Single(dt) => dt.with_timezone(&Utc),
        LocalResult::Ambiguous(earliest, _) => earliest.with_timezone(&Utc),
        LocalResult::None => {
            // Spring-forward gap: advance by 1 hour to the first valid local wall instant.
            let shifted = naive + chrono::Duration::hours(1);
            tz.from_local_datetime(&shifted)
                .earliest()
                .expect("shifted wall time valid")
                .with_timezone(&Utc)
        }
    }
}

/// Formats a UTC instant in the given IANA timezone as `YYYY-MM-DD HH:MM:SS <TZ_ABBR>`.
pub fn format_in_tz(tz: Tz, utc: DateTime<Utc>) -> String {
    let local = utc.with_timezone(&tz);
    local.format("%Y-%m-%d %H:%M:%S %Z").to_string()
}

/// Formats a UTC instant in canonical RFC 3339 whole-second `Z` form (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn format_rfc3339_utc(utc: DateTime<Utc>) -> String {
    utc.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// Parses an RFC 3339 UTC timestamp strictly requiring trailing `Z`.
pub fn parse_rfc3339_utc(raw: &str) -> Option<DateTime<Utc>> {
    if !raw.ends_with('Z') {
        return None;
    }
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}

#[cfg(feature = "adjustable")]
pub mod adjustable {
    use std::sync::{Arc, RwLock};

    use async_nats::jetstream;
    use chrono::{DateTime, Utc};
    use futures::StreamExt;

    use crate::{Clock, ClockState};

    pub const DEFAULT_BUCKET: &str = "dev_clock";
    pub const STATE_KEY: &str = "state";

    /// Multi-process adjustable clock synced via a NATS JetStream KV bucket.
    #[derive(Clone)]
    pub struct NatsKvClock {
        state: Arc<RwLock<ClockState>>,
    }

    impl NatsKvClock {
        /// Connects to the NATS KV bucket, loads the initial clock state, and spawns a watcher task.
        pub async fn connect(
            js: &jetstream::Context,
            bucket: &str,
        ) -> Result<Self, async_nats::Error> {
            let store = match js.get_key_value(bucket).await {
                Ok(s) => s,
                Err(_) => {
                    js.create_key_value(jetstream::kv::Config {
                        bucket: bucket.to_owned(),
                        history: 1,
                        ..Default::default()
                    })
                    .await?
                }
            };

            let initial = match store.get(STATE_KEY).await? {
                Some(bytes) => {
                    serde_json::from_slice::<ClockState>(&bytes).unwrap_or(ClockState::Live)
                }
                None => ClockState::Live,
            };
            let state = Arc::new(RwLock::new(initial));
            let watch_state = Arc::clone(&state);

            if let Ok(mut watcher) = store.watch(STATE_KEY).await {
                tokio::spawn(async move {
                    while let Some(item) = watcher.next().await {
                        match item {
                            Ok(entry) => {
                                let next = match entry.operation {
                                    jetstream::kv::Operation::Delete
                                    | jetstream::kv::Operation::Purge => ClockState::Live,
                                    jetstream::kv::Operation::Put => {
                                        serde_json::from_slice::<ClockState>(&entry.value)
                                            .unwrap_or(ClockState::Live)
                                    }
                                };
                                if let Ok(mut guard) = watch_state.write() {
                                    *guard = next;
                                }
                            }
                            Err(err) => {
                                tracing::warn!(error = %err, "adjustable clock watcher error");
                            }
                        }
                    }
                });
            }

            Ok(Self { state })
        }

        pub fn current_state(&self) -> ClockState {
            self.state
                .read()
                .map(|g| g.clone())
                .unwrap_or(ClockState::Live)
        }
    }

    impl Clock for NatsKvClock {
        fn now(&self) -> DateTime<Utc> {
            self.current_state().resolve(Utc::now())
        }
    }

    /// Writes a new `ClockState` to the NATS KV bucket.
    pub async fn put_state(
        js: &jetstream::Context,
        bucket: &str,
        state: &ClockState,
    ) -> Result<(), async_nats::Error> {
        let store = match js.get_key_value(bucket).await {
            Ok(s) => s,
            Err(_) => {
                js.create_key_value(jetstream::kv::Config {
                    bucket: bucket.to_owned(),
                    history: 1,
                    ..Default::default()
                })
                .await?
            }
        };
        let payload = serde_json::to_vec(state)?;
        store.put(STATE_KEY, payload.into()).await?;
        Ok(())
    }

    /// Resets the adjustable clock bucket back to `Live`.
    pub async fn reset(js: &jetstream::Context, bucket: &str) -> Result<(), async_nats::Error> {
        put_state(js, bucket, &ClockState::Live).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::Europe::London;

    #[test]
    fn converts_winter_gmt_and_summer_bst_to_utc_and_formats_local() {
        // March 3, 2026 is GMT (+00:00)
        let winter_utc =
            local_wall_time_to_utc(London, NaiveDate::from_ymd_opt(2026, 3, 3).unwrap(), 20, 0);
        assert_eq!(format_rfc3339_utc(winter_utc), "2026-03-03T20:00:00Z");
        assert_eq!(format_in_tz(London, winter_utc), "2026-03-03 20:00:00 GMT");

        // July 15, 2026 is BST (+01:00)
        let summer_utc =
            local_wall_time_to_utc(London, NaiveDate::from_ymd_opt(2026, 7, 15).unwrap(), 20, 0);
        assert_eq!(format_rfc3339_utc(summer_utc), "2026-07-15T19:00:00Z");
        assert_eq!(format_in_tz(London, summer_utc), "2026-07-15 20:00:00 BST");
    }

    #[test]
    fn strict_utc_parser_rejects_non_z_offsets() {
        assert!(parse_rfc3339_utc("2026-03-04T08:30:00Z").is_some());
        assert!(parse_rfc3339_utc("2026-03-04T08:30:00+01:00").is_none());
    }

    #[test]
    fn manual_clock_advances_deterministically() {
        let t0 = parse_rfc3339_utc("2026-03-02T10:00:00Z").unwrap();
        let clk = ManualClock::new(t0);
        assert_eq!(clk.now(), t0);
        let t1 = clk.advance_seconds(90);
        assert_eq!(format_rfc3339_utc(t1), "2026-03-02T10:01:30Z");
    }

    #[test]
    fn system_clock_and_clock_state_truncate_to_whole_seconds() {
        let sys_now = SystemClock.now();
        assert_eq!(sys_now.timestamp_subsec_nanos(), 0);

        let subsec = DateTime::from_timestamp(1_772_609_999, 987_654_321).unwrap();
        let live = ClockState::Live.resolve(subsec);
        assert_eq!(live.timestamp_subsec_nanos(), 0);
        assert_eq!(live.timestamp(), 1_772_609_999);

        let frozen = ClockState::Frozen { at: subsec }.resolve(Utc::now());
        assert_eq!(frozen.timestamp_subsec_nanos(), 0);
        assert_eq!(frozen.timestamp(), 1_772_609_999);

        let offset = ClockState::Offset { offset_seconds: 60 }.resolve(subsec);
        assert_eq!(offset.timestamp_subsec_nanos(), 0);
        assert_eq!(offset.timestamp(), 1_772_610_059);
    }
}

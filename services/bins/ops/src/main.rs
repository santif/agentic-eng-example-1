//! Development-only control plane (`ops`): clock control, token minting, event bus inspection/injection,
//! quiescence verification (`/settled`), and multi-pass clean reset (`/reset`).
//! Requires `--features ops/dev-clock`; excluded from production builds.
//! @implements ADR-0006, ADR-0008

#[cfg(not(feature = "dev-clock"))]
fn main() {
    eprintln!(
        "ops is a development-only binary and must be compiled with --features ops/dev-clock"
    );
    std::process::exit(2);
}

/// Classifies PostgreSQL `TRUNCATE` deadlock contention (`SQLSTATE 40P01` or `"deadlock detected"`)
/// so `POST /reset` retries boundedly when a background worker or `outbox-relay` is closing an
/// overlapping transaction in a different table lock order.
#[cfg_attr(not(any(test, feature = "dev-clock")), allow(dead_code))]
fn is_truncate_deadlock_error(sqlstate: Option<&str>, message: &str) -> bool {
    matches!(sqlstate, Some("40P01")) || message.to_ascii_lowercase().contains("deadlock detected")
}

#[cfg(feature = "dev-clock")]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dev_ops::run().await
}

#[cfg(feature = "dev-clock")]
mod dev_ops {
    use std::collections::BTreeMap;
    use std::net::SocketAddr;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    use async_nats::jetstream;
    use axum::Router;
    use axum::body::Bytes;
    use axum::extract::{Path, Query, State};
    use axum::http::StatusCode;
    use axum::response::Response;
    use axum::routing::{get, post};
    use chrono::Utc;
    use clock::adjustable::{self, NatsKvClock};
    use clock::{Clock, ClockState};
    use jsonwebtoken::{Algorithm, EncodingKey, Header};
    use serde::{Deserialize, Serialize};
    use serde_json::{Map, Value, json};
    use sqlx::PgPool;
    use uuid::Uuid;

    const CONSUMERS: &[&str] = &[
        "ordering-worker",
        "billing-worker",
        "shipping-worker",
        "notifications-worker",
    ];
    const TRUNCATE_MAX_ATTEMPTS: usize = 6;
    const TRUNCATE_RETRY_BACKOFF: Duration = Duration::from_millis(75);

    pub(crate) fn is_sqlx_truncate_deadlock(err: &sqlx::Error) -> bool {
        let sqlstate = err.as_database_error().and_then(|db| db.code());
        let message = err.to_string();
        super::is_truncate_deadlock_error(sqlstate.as_deref(), &message)
    }

    async fn execute_truncate_with_retry(pool: &PgPool, sql: &str) -> Result<(), String> {
        for attempt in 1..=TRUNCATE_MAX_ATTEMPTS {
            match sqlx::query(sql).execute(pool).await {
                Ok(_) => return Ok(()),
                Err(err) if attempt < TRUNCATE_MAX_ATTEMPTS && is_sqlx_truncate_deadlock(&err) => {
                    tokio::time::sleep(TRUNCATE_RETRY_BACKOFF).await;
                }
                Err(err) => return Err(format!("truncate tables: {err}")),
            }
        }
        unreachable!("truncate retry loop terminates within 1..=TRUNCATE_MAX_ATTEMPTS")
    }

    struct OpsState {
        pool: PgPool,
        js: jetstream::Context,
        clock: NatsKvClock,
        clock_bucket: String,
        jwt_key: String,
        redis_url: Option<String>,
        provider_sim_url: Option<String>,
        mailpit_url: Option<String>,
        http: reqwest::Client,
        reset_epoch: AtomicU64,
    }

    pub async fn run() -> Result<(), Box<dyn std::error::Error>> {
        if let Some(code) = httpkit::maybe_run_healthcheck(8080).await {
            std::process::exit(code);
        }

        shop_runtime::init_tracing("ops");
        let database_url = envcfg::required("DATABASE_URL")?;
        let nats_url = envcfg::required("NATS_URL")?;
        let jwt_key = envcfg::required_secret("JWT_KEY")?.expose().to_owned();
        let bind_addr: SocketAddr = envcfg::string_or("BIND_ADDR", "0.0.0.0:8080").parse()?;
        let clock_bucket = envcfg::string_or("DEV_CLOCK_BUCKET", adjustable::DEFAULT_BUCKET);
        let redis_url = envcfg::optional("REDIS_URL");
        let provider_sim_url = envcfg::optional("PAYMENT_PROVIDER_SIM_URL");
        let mailpit_url = envcfg::optional("MAILPIT_API_URL");

        let pool = pgkit::connect(&database_url, 5).await?;
        let (nats_client, js) = natskit::connect(&nats_url).await?;
        shop_runtime::ensure_shop_streams(&js).await?;
        let clock = NatsKvClock::connect(&js, &clock_bucket)
            .await
            .map_err(|e| format!("dev clock connect failed: {e}"))?;
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()?;

        let state = Arc::new(OpsState {
            pool: pool.clone(),
            js,
            clock,
            clock_bucket,
            jwt_key,
            redis_url,
            provider_sim_url,
            mailpit_url,
            http,
            reset_epoch: AtomicU64::new(Utc::now().timestamp_millis().max(0) as u64),
        });

        let app = Router::new()
            .route("/clock", get(get_clock).put(put_clock).delete(delete_clock))
            .route("/tokens", post(mint_token))
            .route("/events", get(list_events).post(publish_event))
            .route("/consumers/{name}", get(inspect_consumer))
            .route("/settled", get(check_settled))
            .route("/reset", post(reset_stack))
            .with_state(state);

        let app = httpkit::with_health_routes(
            app,
            shop_runtime::pg_and_nats_readiness(pool, nats_client),
        );
        httpkit::serve_with_shutdown(bind_addr, app, None).await?;
        Ok(())
    }

    async fn get_clock(State(state): State<Arc<OpsState>>) -> Response {
        let now = state.clock.now();
        let clock_state = state.clock.current_state();
        httpkit::json_value(
            StatusCode::OK,
            &json!({
                "now": clock::format_rfc3339_utc(now),
                "state": clock_state,
            }),
        )
    }

    #[derive(Debug, Deserialize)]
    struct PutClockRequest {
        at: String,
        #[serde(default = "default_true")]
        stopped: bool,
    }

    fn default_true() -> bool {
        true
    }

    async fn put_clock(State(state): State<Arc<OpsState>>, body: Bytes) -> Response {
        let req: PutClockRequest = match serde_json::from_slice(&body) {
            Ok(r) => r,
            Err(e) => {
                return httpkit::json_value(
                    StatusCode::BAD_REQUEST,
                    &json!({ "error": e.to_string() }),
                );
            }
        };
        let Some(target) = clock::parse_rfc3339_utc(&req.at) else {
            return httpkit::json_value(
                StatusCode::BAD_REQUEST,
                &json!({ "error": "invalid UTC timestamp (expected YYYY-MM-DDTHH:MM:SSZ)" }),
            );
        };
        let next = if req.stopped {
            ClockState::Frozen { at: target }
        } else {
            let offset_seconds = (target - Utc::now()).num_seconds();
            ClockState::Offset { offset_seconds }
        };
        if let Err(e) = adjustable::put_state(&state.js, &state.clock_bucket, &next).await {
            return httpkit::json_value(
                StatusCode::SERVICE_UNAVAILABLE,
                &json!({ "error": e.to_string() }),
            );
        }
        // Small pause so KV watch propagates across services
        tokio::time::sleep(Duration::from_millis(50)).await;
        httpkit::json_value(
            StatusCode::OK,
            &json!({
                "now": clock::format_rfc3339_utc(target),
                "state": next,
            }),
        )
    }

    async fn delete_clock(State(state): State<Arc<OpsState>>) -> Response {
        if let Err(e) =
            adjustable::put_state(&state.js, &state.clock_bucket, &ClockState::Live).await
        {
            return httpkit::json_value(
                StatusCode::SERVICE_UNAVAILABLE,
                &json!({ "error": e.to_string() }),
            );
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        httpkit::json_value(
            StatusCode::OK,
            &json!({
                "now": clock::format_rfc3339_utc(Utc::now()),
                "state": ClockState::Live,
            }),
        )
    }

    #[derive(Debug, Deserialize)]
    struct MintTokenRequest {
        sub: String,
        role: String,
        #[serde(default)]
        email: Option<String>,
        #[serde(default = "default_ttl")]
        ttl_seconds: i64,
        #[serde(default)]
        iss: Option<String>,
        #[serde(default)]
        aud: Option<String>,
        #[serde(default)]
        exp_override: Option<i64>,
        #[serde(default)]
        nbf_override: Option<i64>,
    }

    fn default_ttl() -> i64 {
        3600
    }

    async fn mint_token(State(state): State<Arc<OpsState>>, body: Bytes) -> Response {
        let req: MintTokenRequest = match serde_json::from_slice(&body) {
            Ok(r) => r,
            Err(e) => {
                return httpkit::json_value(
                    StatusCode::BAD_REQUEST,
                    &json!({ "error": e.to_string() }),
                );
            }
        };
        let now_ts = Utc::now().timestamp();
        let exp = req.exp_override.unwrap_or(now_ts + req.ttl_seconds);
        let mut claims = Map::new();
        claims.insert("sub".to_owned(), json!(req.sub));
        claims.insert("role".to_owned(), json!(req.role));
        claims.insert("exp".to_owned(), json!(exp));
        if let Some(email) = req.email {
            claims.insert("email".to_owned(), json!(email));
        }
        if let Some(iss) = req.iss {
            claims.insert("iss".to_owned(), json!(iss));
        }
        if let Some(aud) = req.aud {
            claims.insert("aud".to_owned(), json!(aud));
        }
        if let Some(nbf) = req.nbf_override {
            claims.insert("nbf".to_owned(), json!(nbf));
        }
        let header = Header::new(Algorithm::HS256);
        let key = EncodingKey::from_secret(state.jwt_key.as_bytes());
        match jsonwebtoken::encode(&header, &Value::Object(claims), &key) {
            Ok(token) => httpkit::json_value(StatusCode::OK, &json!({ "token": token })),
            Err(e) => httpkit::json_value(
                StatusCode::INTERNAL_SERVER_ERROR,
                &json!({ "error": e.to_string() }),
            ),
        }
    }

    #[derive(Debug, Deserialize)]
    struct ListEventsQuery {
        #[serde(default = "default_stream")]
        stream: String,
    }

    fn default_stream() -> String {
        "events".to_owned()
    }

    async fn list_events(
        State(state): State<Arc<OpsState>>,
        Query(q): Query<ListEventsQuery>,
    ) -> Response {
        let stream_name = match q.stream.as_str() {
            "rejected" => shop_envelope::REJECTED_STREAM,
            _ => shop_envelope::EVENTS_STREAM,
        };
        let mut stream = match state.js.get_stream(stream_name).await {
            Ok(s) => s,
            Err(e) => {
                return httpkit::json_value(
                    StatusCode::SERVICE_UNAVAILABLE,
                    &json!({ "error": e.to_string() }),
                );
            }
        };
        let info = match stream.info().await {
            Ok(i) => i,
            Err(e) => {
                return httpkit::json_value(
                    StatusCode::SERVICE_UNAVAILABLE,
                    &json!({ "error": e.to_string() }),
                );
            }
        };

        let mut messages = Vec::new();
        if info.state.messages > 0 {
            for seq in info.state.first_sequence..=info.state.last_sequence {
                if let Ok(msg) = stream.get_raw_message(seq).await {
                    let payload_val: Value =
                        serde_json::from_slice(&msg.payload).unwrap_or_else(|_| {
                            Value::String(String::from_utf8_lossy(&msg.payload).to_string())
                        });
                    messages.push(json!({
                        "seq": seq,
                        "subject": msg.subject,
                        "payload": payload_val,
                    }));
                }
            }
        }
        httpkit::json_value(
            StatusCode::OK,
            &json!({ "stream": stream_name, "messages": messages }),
        )
    }

    #[derive(Debug, Deserialize)]
    struct PublishEventRequest {
        subject: String,
        #[serde(default)]
        payload: Option<Value>,
        #[serde(default)]
        raw_payload: Option<String>,
        #[serde(default)]
        msg_id: Option<String>,
    }

    async fn publish_event(State(state): State<Arc<OpsState>>, body: Bytes) -> Response {
        let req: PublishEventRequest = match serde_json::from_slice(&body) {
            Ok(r) => r,
            Err(e) => {
                return httpkit::json_value(
                    StatusCode::BAD_REQUEST,
                    &json!({ "error": e.to_string() }),
                );
            }
        };
        let bytes = match (req.payload, req.raw_payload) {
            (Some(v), _) => v.to_string().into_bytes(),
            (None, Some(s)) => s.into_bytes(),
            (None, None) => {
                return httpkit::json_value(
                    StatusCode::BAD_REQUEST,
                    &json!({ "error": "either payload or raw_payload is required" }),
                );
            }
        };
        let epoch = state.reset_epoch.load(Ordering::Relaxed);
        let msg_id = match req.msg_id {
            Some(id) => format!("r{epoch}-{id}"),
            None => format!("ops-{}", Uuid::new_v4()),
        };
        match natskit::publish_with_msg_id(&state.js, &req.subject, &msg_id, &bytes).await {
            Ok(()) => httpkit::json_value(
                StatusCode::ACCEPTED,
                &json!({ "published": true, "msg_id": msg_id }),
            ),
            Err(e) => httpkit::json_value(
                StatusCode::SERVICE_UNAVAILABLE,
                &json!({ "error": e.to_string() }),
            ),
        }
    }

    async fn inspect_consumer(
        State(state): State<Arc<OpsState>>,
        Path(name): Path<String>,
    ) -> Response {
        let stream = match state.js.get_stream(shop_envelope::EVENTS_STREAM).await {
            Ok(s) => s,
            Err(e) => {
                return httpkit::json_value(
                    StatusCode::SERVICE_UNAVAILABLE,
                    &json!({ "error": e.to_string() }),
                );
            }
        };
        let mut consumer: jetstream::consumer::PullConsumer = match stream.get_consumer(&name).await
        {
            Ok(c) => c,
            Err(e) => {
                return httpkit::json_value(
                    StatusCode::NOT_FOUND,
                    &json!({ "error": e.to_string() }),
                );
            }
        };
        let info = match consumer.info().await {
            Ok(i) => i,
            Err(e) => {
                return httpkit::json_value(
                    StatusCode::SERVICE_UNAVAILABLE,
                    &json!({ "error": e.to_string() }),
                );
            }
        };
        httpkit::json_value(
            StatusCode::OK,
            &json!({
                "name": info.name,
                "num_pending": info.num_pending,
                "num_ack_pending": info.num_ack_pending,
                "num_redelivered": info.num_redelivered,
                "delivered_consumer_seq": info.delivered.consumer_sequence,
                "delivered_stream_seq": info.delivered.stream_sequence,
                "ack_floor_consumer_seq": info.ack_floor.consumer_sequence,
                "ack_floor_stream_seq": info.ack_floor.stream_sequence,
            }),
        )
    }

    #[derive(Debug, Deserialize)]
    struct SettledQuery {
        #[serde(default)]
        allow_unsettled: bool,
        #[serde(default)]
        allow_pending_mail: bool,
    }

    #[derive(Debug, Serialize)]
    struct SettledReport {
        settled: bool,
        stream_last_seq: u64,
        outbox: BTreeMap<String, i64>,
        consumers: BTreeMap<String, i64>,
        billing_unsettled: i64,
        billing_due_lapse: i64,
        pending_emails: i64,
    }

    async fn check_settled(
        State(state): State<Arc<OpsState>>,
        Query(q): Query<SettledQuery>,
    ) -> Response {
        // 4-step causal quiescence check (zero false positives across outbox <-> NATS <-> worker cycles):
        // 1. Capture stream last_sequence BEFORE inspecting consumers.
        let seq_before = match state.js.get_stream(shop_envelope::EVENTS_STREAM).await {
            Ok(mut s) => s.info().await.map(|i| i.state.last_sequence).unwrap_or(0),
            Err(_) => 0,
        };

        // 2. Inspect all JetStream durable consumers.
        let mut consumers = BTreeMap::new();
        for consumer in CONSUMERS {
            let lag = match natskit::consumer_lag(&state.js, shop_envelope::EVENTS_STREAM, consumer)
                .await
            {
                Ok(n) => n as i64,
                Err(_) => -1, // Consumer must exist before claiming settled
            };
            consumers.insert((*consumer).to_owned(), lag);
        }

        // 3. Inspect DB state AFTER consumers (so any DB writes committed prior to consumer ack are visible).
        let mut outbox = BTreeMap::new();
        for schema in ["ordering", "billing", "shipping"] {
            let count = pgkit::count_unpublished_outbox(&state.pool, schema)
                .await
                .unwrap_or(-1);
            outbox.insert(schema.to_owned(), count);
        }

        let billing_unsettled = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM billing.payments WHERE unsettled = TRUE",
        )
        .fetch_one(&state.pool)
        .await
        .unwrap_or(-1);

        let now = state.clock.now();
        let billing_due_lapse = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM billing.payments WHERE stage = 'open' AND order_cut_off <= $1",
        )
        .bind(now)
        .fetch_one(&state.pool)
        .await
        .unwrap_or(-1);

        let pending_emails = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM notifications.emails WHERE delivered_at IS NULL AND given_up_at IS NULL",
        )
        .fetch_one(&state.pool)
        .await
        .unwrap_or(-1);

        // 4. Verify no new message entered the stream while we inspected consumers and DB.
        let seq_after = match state.js.get_stream(shop_envelope::EVENTS_STREAM).await {
            Ok(mut s) => s.info().await.map(|i| i.state.last_sequence).unwrap_or(0),
            Err(_) => 0,
        };

        let stream_stable = seq_before == seq_after;
        let outbox_clean = outbox.values().all(|&c| c == 0);
        let consumers_clean = consumers.values().all(|&c| c == 0);
        let billing_clean = (q.allow_unsettled || billing_unsettled == 0) && billing_due_lapse == 0;
        let mail_clean = q.allow_pending_mail || pending_emails == 0;
        let settled =
            stream_stable && outbox_clean && consumers_clean && billing_clean && mail_clean;

        let report = SettledReport {
            settled,
            stream_last_seq: seq_after,
            outbox,
            consumers,
            billing_unsettled,
            billing_due_lapse,
            pending_emails,
        };
        httpkit::json_value(StatusCode::OK, &serde_json::to_value(report).unwrap())
    }

    async fn reset_stack(State(state): State<Arc<OpsState>>) -> Response {
        if let Err(err) = perform_reset(&state).await {
            return httpkit::json_value(StatusCode::SERVICE_UNAVAILABLE, &json!({ "error": err }));
        }
        httpkit::json_value(StatusCode::OK, &json!({ "reset": true }))
    }

    async fn perform_reset(state: &OpsState) -> Result<(), String> {
        // 1. Advance reset epoch so post-reset synthetic Nats-Msg-Id values never collide
        // with JetStream's 2-minute duplicate window from earlier test runs, and reset clock.
        state.reset_epoch.fetch_add(1, Ordering::Relaxed);
        adjustable::put_state(&state.js, &state.clock_bucket, &ClockState::Live)
            .await
            .map_err(|e| format!("reset clock: {e}"))?;

        // 2. Reset external dev dependencies (payment-provider-sim and Mailpit)
        if let Some(sim_url) = &state.provider_sim_url {
            let url = format!("{}/reset", sim_url.trim_end_matches('/'));
            let _ = state.http.post(&url).send().await;
        }
        if let Some(mailpit_url) = &state.mailpit_url {
            let url = format!("{}/api/v1/messages", mailpit_url.trim_end_matches('/'));
            let _ = state.http.delete(&url).send().await;
        }

        // 3. Two-pass purge + truncate so any in-flight relay/worker messages are completely cleared
        for pass in 0..2 {
            for stream_name in [shop_envelope::EVENTS_STREAM, shop_envelope::REJECTED_STREAM] {
                if let Ok(stream) = state.js.get_stream(stream_name).await {
                    let _ = stream.purge().await;
                }
            }

            let sql = "TRUNCATE TABLE \
                ordering.order_history, ordering.refunds, ordering.order_lines, ordering.orders, \
                ordering.products, ordering.requests, ordering.handled_events, ordering.outbox, \
                billing.escalations, billing.refunds, billing.payment_attempts, billing.payments, \
                billing.requests, billing.handled_events, billing.outbox, \
                shipping.escalations, shipping.shipment_lines, shipping.shipments, \
                shipping.requests, shipping.handled_events, shipping.outbox, \
                notifications.waiting_news, notifications.recipients, notifications.emails, \
                notifications.handled_events \
                RESTART IDENTITY CASCADE";
            execute_truncate_with_retry(&state.pool, sql).await?;

            sqlx::query("ALTER SEQUENCE ordering.order_number_seq RESTART WITH 1001")
                .execute(&state.pool)
                .await
                .map_err(|e| format!("reset order_number_seq: {e}"))?;
            sqlx::query("ALTER SEQUENCE ordering.refund_reference_seq RESTART WITH 1")
                .execute(&state.pool)
                .await
                .map_err(|e| format!("reset refund_reference_seq: {e}"))?;

            if pass == 0 {
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
        }

        // Clear Mailpit again after DB truncation in case notifications-mailer flushed an old row mid-reset
        if let Some(mailpit_url) = &state.mailpit_url {
            let url = format!("{}/api/v1/messages", mailpit_url.trim_end_matches('/'));
            let _ = state.http.delete(&url).send().await;
        }

        // 4. Clear Redis rate-limit and BFF session keys across all gateway & portal prefixes
        if let Some(redis_url) = &state.redis_url {
            for ctx in ["ordering", "billing", "shipping"] {
                if let Ok(limiter) = rediskit::RateLimiter::connect(
                    redis_url,
                    format!("rl:{ctx}"),
                    rediskit::RateLimitConfig {
                        max_requests: 1,
                        window_seconds: 1,
                        fail_mode: rediskit::FailMode::FailOpen,
                    },
                )
                .await
                {
                    let _ = limiter.clear_prefix().await;
                }
            }
            if let Ok(kv) = rediskit::RedisKvStore::connect(redis_url).await {
                let _ = kv.clear_prefix("bff:sess").await;
                let _ = kv.clear_prefix("rl:bff").await;
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::is_truncate_deadlock_error;

    #[test]
    fn classifies_postgres_deadlock_sqlstate_and_message_only_for_deadlocks() {
        assert!(is_truncate_deadlock_error(
            Some("40P01"),
            "relation lock failure"
        ));
        assert!(is_truncate_deadlock_error(
            None,
            "error returned from database: Deadlock Detected while waiting for AccessExclusiveLock"
        ));
        assert!(!is_truncate_deadlock_error(
            Some("42P01"),
            "relation \"ordering.orders\" does not exist"
        ));
        assert!(!is_truncate_deadlock_error(
            Some("55P03"),
            "lock not available"
        ));
        assert!(!is_truncate_deadlock_error(None, "connection refused"));
    }

    #[cfg(feature = "dev-clock")]
    #[test]
    fn classifies_sqlx_error_deadlock_variants() {
        let deadlock_err =
            sqlx::Error::Protocol("ERROR: deadlock detected (SQLSTATE 40P01)".into());
        assert!(super::dev_ops::is_sqlx_truncate_deadlock(&deadlock_err));

        let non_deadlock_err = sqlx::Error::RowNotFound;
        assert!(!super::dev_ops::is_sqlx_truncate_deadlock(
            &non_deadlock_err
        ));
    }
}

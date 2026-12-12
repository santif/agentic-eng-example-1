//! Shop Time (`Europe/London`) display helpers and RFC 3339 whole-second UTC wire formatting.
//! @implements ADR-0011, ADR-0016

use chrono::{DateTime, SecondsFormat, Utc};
use chrono_tz::Europe::London;

/// Returns the current instant formatted as whole-second RFC 3339 UTC (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn now_utc_wire() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// Formats the current instant in Shop Time (`Europe/London`) for header/UI display.
pub fn now_shop_display() -> String {
    format_in_shop_time(Utc::now())
}

/// Converts a UTC `DateTime` into Shop Time (`Europe/London`) display form (`YYYY-MM-DD HH:MM GMT/BST`).
pub fn format_in_shop_time(dt: DateTime<Utc>) -> String {
    let london = dt.with_timezone(&London);
    london.format("%Y-%m-%d %H:%M %Z").to_string()
}

/// Parses an RFC 3339 UTC wire timestamp and formats it in Shop Time (`Europe/London`).
/// Falls back to the raw string if unparseable.
pub fn format_wire_utc_in_shop_time(raw: &str) -> String {
    DateTime::parse_from_rfc3339(raw)
        .map(|dt| format_in_shop_time(dt.with_timezone(&Utc)))
        .unwrap_or_else(|_| raw.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_winter_and_summer_utc_instants_to_europe_london() {
        assert_eq!(
            format_wire_utc_in_shop_time("2026-01-15T12:00:00Z"),
            "2026-01-15 12:00 GMT"
        );
        assert_eq!(
            format_wire_utc_in_shop_time("2026-06-10T11:00:00Z"),
            "2026-06-10 12:00 BST"
        );
    }
}

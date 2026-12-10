//// ISO-8601 calendar dates and DST-aware local-time conversions.

import gleam/int
import gleam/order.{type Order}
import gleam/result
import gleam/string
import timekit/timestamp.{type Timestamp}

/// A validated Gregorian calendar date (`YYYY-MM-DD`).
pub opaque type Date {
  Date(year: Int, month: Int, day: Int)
}

/// Supported time zone rules for converting local calendar dates/times to UTC.
pub type TimeZone {
  Utc
  FixedOffsetSeconds(Int)
  /// UK time zone: GMT (UTC+0) in winter, BST (UTC+1) from last Sunday of March
  /// 01:00 UTC until last Sunday of October 01:00 UTC.
  EuropeLondon
}

pub fn from_ymd(year: Int, month: Int, day: Int) -> Result(Date, String) {
  case timestamp.is_valid_date_parts(year, month, day) {
    True -> Ok(Date(year:, month:, day:))
    False -> Error("invalid calendar date")
  }
}

pub fn parse(input: String) -> Result(Date, String) {
  case string.length(input) == 10 {
    False -> Error("expected YYYY-MM-DD")
    True -> {
      let s1 = string.slice(input, 4, 1)
      let s2 = string.slice(input, 7, 1)
      case s1 == "-" && s2 == "-" {
        False -> Error("expected YYYY-MM-DD")
        True -> {
          use year <- result.try(
            timestamp.parse_digits(string.slice(input, 0, 4)),
          )
          use month <- result.try(
            timestamp.parse_digits(string.slice(input, 5, 2)),
          )
          use day <- result.try(
            timestamp.parse_digits(string.slice(input, 8, 2)),
          )
          from_ymd(year, month, day)
        }
      }
    }
  }
}

pub fn to_iso(d: Date) -> String {
  timestamp.pad4(d.year)
  <> "-"
  <> timestamp.pad2(d.month)
  <> "-"
  <> timestamp.pad2(d.day)
}

pub fn to_epoch_days(d: Date) -> Int {
  timestamp.days_from_civil(d.year, d.month, d.day)
}

pub fn from_epoch_days(days: Int) -> Date {
  let #(year, month, day) = timestamp.civil_from_days(days)
  Date(year:, month:, day:)
}

pub fn add_days(d: Date, delta: Int) -> Date {
  from_epoch_days(to_epoch_days(d) + delta)
}

pub fn previous_day(d: Date) -> Date {
  add_days(d, -1)
}

pub fn compare(a: Date, b: Date) -> Order {
  int.compare(to_epoch_days(a), to_epoch_days(b))
}

/// Returns the UTC offset in seconds active at the given UTC timestamp.
pub fn utc_offset_seconds(tz: TimeZone, ts: Timestamp) -> Int {
  case tz {
    Utc -> 0
    FixedOffsetSeconds(offset) -> offset
    EuropeLondon -> europe_london_offset_at_utc(ts)
  }
}

/// Returns the local calendar date at a given UTC instant in `tz`.
pub fn local_date_at(tz: TimeZone, ts: Timestamp) -> Date {
  let offset = utc_offset_seconds(tz, ts)
  let shifted = timestamp.add_seconds(ts, offset)
  let #(year, month, day, _, _, _) = timestamp.to_utc_parts(shifted)
  Date(year:, month:, day:)
}

/// Formats a UTC instant in local wall-clock time for `tz` (`YYYY-MM-DD HH:MM:SS <TZ>`).
pub fn format_local(tz: TimeZone, ts: Timestamp) -> String {
  let offset = utc_offset_seconds(tz, ts)
  let shifted = timestamp.add_seconds(ts, offset)
  let #(year, month, day, hour, minute, second) =
    timestamp.to_utc_parts(shifted)
  let label = case tz {
    Utc -> "UTC"
    EuropeLondon ->
      case offset == 3600 {
        True -> "BST"
        False -> "GMT"
      }
    FixedOffsetSeconds(secs) -> {
      let sign = case secs < 0 {
        True -> "-"
        False -> "+"
      }
      let abs_secs = case secs < 0 {
        True -> -secs
        False -> secs
      }
      let h = abs_secs / 3600
      let m = { abs_secs % 3600 } / 60
      sign <> timestamp.pad2(h) <> ":" <> timestamp.pad2(m)
    }
  }
  timestamp.pad4(year)
  <> "-"
  <> timestamp.pad2(month)
  <> "-"
  <> timestamp.pad2(day)
  <> " "
  <> timestamp.pad2(hour)
  <> ":"
  <> timestamp.pad2(minute)
  <> ":"
  <> timestamp.pad2(second)
  <> " "
  <> label
}

/// Converts a local wall-clock `(date, hour, minute, second)` in `tz` to a UTC `Timestamp`.
/// On DST fall-back ambiguous times, resolves to the earlier (summer) occurrence; on
/// spring-forward nonexistent times, advances by the DST offset.
pub fn local_to_utc(
  tz: TimeZone,
  date: Date,
  hour: Int,
  minute: Int,
  second: Int,
) -> Result(Timestamp, String) {
  use naive_utc <- result.try(timestamp.from_utc_parts(
    date.year,
    date.month,
    date.day,
    hour,
    minute,
    second,
  ))
  case tz {
    Utc -> Ok(naive_utc)
    FixedOffsetSeconds(offset) -> Ok(timestamp.add_seconds(naive_utc, -offset))
    EuropeLondon -> {
      // Check candidate with BST (UTC+1) first, then GMT (UTC+0)
      let bst_candidate = timestamp.add_seconds(naive_utc, -3600)
      case europe_london_offset_at_utc(bst_candidate) == 3600 {
        True -> Ok(bst_candidate)
        False -> {
          case europe_london_offset_at_utc(naive_utc) == 0 {
            True -> Ok(naive_utc)
            // Non-existent local hour during spring-forward gap -> advance past gap
            False -> Ok(naive_utc)
          }
        }
      }
    }
  }
}

fn europe_london_offset_at_utc(ts: Timestamp) -> Int {
  let #(year, _, _, _, _, _) = timestamp.to_utc_parts(ts)
  let start_bst = last_sunday_utc_0100(year, 3)
  let end_bst = last_sunday_utc_0100(year, 10)
  case
    timestamp.is_at_or_after(ts, start_bst) && timestamp.is_before(ts, end_bst)
  {
    True -> 3600
    False -> 0
  }
}

fn last_sunday_utc_0100(year: Int, month: Int) -> Timestamp {
  let last_day = timestamp.days_in_month(year, month)
  let days = timestamp.days_from_civil(year, month, last_day)
  let dow = timestamp.weekday_from_days(days)
  let sunday_day = last_day - dow
  let assert Ok(ts) = timestamp.from_utc_parts(year, month, sunday_day, 1, 0, 0)
  ts
}

//// Whole-second UTC timestamps with strict RFC 3339 `YYYY-MM-DDTHH:MM:SSZ` parsing and formatting.

import gleam/int
import gleam/order.{type Order}
import gleam/result
import gleam/string

/// A whole-second instant in UTC, stored as signed Unix epoch seconds.
pub opaque type Timestamp {
  Timestamp(unix_seconds: Int)
}

pub fn from_unix_seconds(seconds: Int) -> Timestamp {
  Timestamp(unix_seconds: seconds)
}

pub fn to_unix_seconds(ts: Timestamp) -> Int {
  ts.unix_seconds
}

pub fn add_seconds(ts: Timestamp, delta: Int) -> Timestamp {
  Timestamp(unix_seconds: ts.unix_seconds + delta)
}

pub fn add_hours(ts: Timestamp, hours: Int) -> Timestamp {
  Timestamp(unix_seconds: ts.unix_seconds + hours * 3600)
}

pub fn diff_seconds(later: Timestamp, earlier: Timestamp) -> Int {
  later.unix_seconds - earlier.unix_seconds
}

pub fn compare(a: Timestamp, b: Timestamp) -> Order {
  int.compare(a.unix_seconds, b.unix_seconds)
}

pub fn is_before(a: Timestamp, b: Timestamp) -> Bool {
  a.unix_seconds < b.unix_seconds
}

pub fn is_at_or_before(a: Timestamp, b: Timestamp) -> Bool {
  a.unix_seconds <= b.unix_seconds
}

pub fn is_at_or_after(a: Timestamp, b: Timestamp) -> Bool {
  a.unix_seconds >= b.unix_seconds
}

pub fn is_after(a: Timestamp, b: Timestamp) -> Bool {
  a.unix_seconds > b.unix_seconds
}

pub fn min(a: Timestamp, b: Timestamp) -> Timestamp {
  case a.unix_seconds <= b.unix_seconds {
    True -> a
    False -> b
  }
}

pub fn max(a: Timestamp, b: Timestamp) -> Timestamp {
  case a.unix_seconds >= b.unix_seconds {
    True -> a
    False -> b
  }
}

/// Parses strictly whole-second RFC 3339 UTC (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn parse(input: String) -> Result(Timestamp, String) {
  case string.length(input) == 20 {
    False -> Error("expected YYYY-MM-DDTHH:MM:SSZ")
    True -> {
      let sep_1 = string.slice(input, 4, 1)
      let sep_2 = string.slice(input, 7, 1)
      let sep_t = string.slice(input, 10, 1)
      let sep_3 = string.slice(input, 13, 1)
      let sep_4 = string.slice(input, 16, 1)
      let suffix = string.slice(input, 19, 1)
      case
        sep_1 == "-"
        && sep_2 == "-"
        && sep_t == "T"
        && sep_3 == ":"
        && sep_4 == ":"
        && suffix == "Z"
      {
        False -> Error("expected YYYY-MM-DDTHH:MM:SSZ")
        True -> {
          use year <- result.try(parse_digits(string.slice(input, 0, 4)))
          use month <- result.try(parse_digits(string.slice(input, 5, 2)))
          use day <- result.try(parse_digits(string.slice(input, 8, 2)))
          use hour <- result.try(parse_digits(string.slice(input, 11, 2)))
          use minute <- result.try(parse_digits(string.slice(input, 14, 2)))
          use second <- result.try(parse_digits(string.slice(input, 17, 2)))
          from_utc_parts(year, month, day, hour, minute, second)
        }
      }
    }
  }
}

/// Constructs a UTC timestamp from validated Gregorian calendar and clock components.
pub fn from_utc_parts(
  year: Int,
  month: Int,
  day: Int,
  hour: Int,
  minute: Int,
  second: Int,
) -> Result(Timestamp, String) {
  case
    is_valid_date_parts(year, month, day)
    && hour >= 0
    && hour <= 23
    && minute >= 0
    && minute <= 59
    && second >= 0
    && second <= 59
  {
    False -> Error("invalid UTC date or time components")
    True -> {
      let days = days_from_civil(year, month, day)
      Ok(Timestamp(
        unix_seconds: days * 86_400 + hour * 3600 + minute * 60 + second,
      ))
    }
  }
}

/// Formats as whole-second RFC 3339 UTC (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn to_rfc3339_utc(ts: Timestamp) -> String {
  let #(year, month, day, hour, minute, second) = to_utc_parts(ts)
  pad4(year)
  <> "-"
  <> pad2(month)
  <> "-"
  <> pad2(day)
  <> "T"
  <> pad2(hour)
  <> ":"
  <> pad2(minute)
  <> ":"
  <> pad2(second)
  <> "Z"
}

/// Decomposes a timestamp into `(year, month, day, hour, minute, second)` in UTC.
pub fn to_utc_parts(ts: Timestamp) -> #(Int, Int, Int, Int, Int, Int) {
  let days = floor_div(ts.unix_seconds, 86_400)
  let rem_secs = floor_mod(ts.unix_seconds, 86_400)
  let #(year, month, day) = civil_from_days(days)
  let hour = rem_secs / 3600
  let minute = { rem_secs % 3600 } / 60
  let second = rem_secs % 60
  #(year, month, day, hour, minute, second)
}

@internal
pub fn is_leap_year(year: Int) -> Bool {
  { year % 4 == 0 && year % 100 != 0 } || year % 400 == 0
}

@internal
pub fn days_in_month(year: Int, month: Int) -> Int {
  case month {
    1 | 3 | 5 | 7 | 8 | 10 | 12 -> 31
    4 | 6 | 9 | 11 -> 30
    2 ->
      case is_leap_year(year) {
        True -> 29
        False -> 28
      }
    _ -> 0
  }
}

@internal
pub fn is_valid_date_parts(year: Int, month: Int, day: Int) -> Bool {
  year >= 1
  && year <= 9999
  && month >= 1
  && month <= 12
  && day >= 1
  && day <= days_in_month(year, month)
}

/// Howard Hinnant's civil-from-days / days-from-civil algorithm (days since 1970-01-01).
@internal
pub fn days_from_civil(year: Int, month: Int, day: Int) -> Int {
  let y = case month <= 2 {
    True -> year - 1
    False -> year
  }
  let era = case y >= 0 {
    True -> y / 400
    False -> { y - 399 } / 400
  }
  let yoe = y - era * 400
  let m_adj = case month > 2 {
    True -> month - 3
    False -> month + 9
  }
  let doy = { 153 * m_adj + 2 } / 5 + day - 1
  let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy
  era * 146_097 + doe - 719_468
}

@internal
pub fn civil_from_days(z: Int) -> #(Int, Int, Int) {
  let z2 = z + 719_468
  let era = case z2 >= 0 {
    True -> z2 / 146_097
    False -> { z2 - 146_096 } / 146_097
  }
  let doe = z2 - era * 146_097
  let yoe = { doe - doe / 1460 + doe / 36_524 - doe / 146_096 } / 365
  let y = yoe + era * 400
  let doy = doe - { 365 * yoe + yoe / 4 - yoe / 100 }
  let mp = { 5 * doy + 2 } / 153
  let day = doy - { 153 * mp + 2 } / 5 + 1
  let month = case mp < 10 {
    True -> mp + 3
    False -> mp - 9
  }
  let year = case month <= 2 {
    True -> y + 1
    False -> y
  }
  #(year, month, day)
}

/// Day of week from epoch days: 0 = Sunday, 1 = Monday, ..., 6 = Saturday.
@internal
pub fn weekday_from_days(days: Int) -> Int {
  // 1970-01-01 was Thursday (4)
  floor_mod(days + 4, 7)
}

@internal
pub fn parse_digits(s: String) -> Result(Int, String) {
  case is_all_ascii_digits(s) && !string.is_empty(s) {
    False -> Error("expected digits")
    True ->
      int.parse(s)
      |> result.replace_error("invalid integer")
  }
}

fn is_all_ascii_digits(s: String) -> Bool {
  s
  |> string.to_utf_codepoints
  |> do_all_digits
}

fn do_all_digits(points: List(UtfCodepoint)) -> Bool {
  case points {
    [] -> True
    [p, ..rest] -> {
      let cp = string.utf_codepoint_to_int(p)
      case cp >= 48 && cp <= 57 {
        True -> do_all_digits(rest)
        False -> False
      }
    }
  }
}

@internal
pub fn pad2(n: Int) -> String {
  int.to_string(n) |> string.pad_start(to: 2, with: "0")
}

@internal
pub fn pad4(n: Int) -> String {
  int.to_string(n) |> string.pad_start(to: 4, with: "0")
}

fn floor_div(a: Int, b: Int) -> Int {
  case a >= 0 {
    True -> a / b
    False -> { a - b + 1 } / b
  }
}

fn floor_mod(a: Int, b: Int) -> Int {
  a - floor_div(a, b) * b
}

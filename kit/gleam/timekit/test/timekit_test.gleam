import gleeunit
import timekit/calendar
import timekit/clock
import timekit/timestamp

pub fn main() -> Nil {
  gleeunit.main()
}

pub fn parse_and_format_utc_timestamp_test() {
  let assert Ok(ts) = timestamp.parse("2026-03-02T10:15:00Z")
  assert timestamp.to_rfc3339_utc(ts) == "2026-03-02T10:15:00Z"

  // Rejects offsets and fractional seconds
  assert timestamp.parse("2026-03-02T10:15:00+02:00")
    == Error("expected YYYY-MM-DDTHH:MM:SSZ")
  assert timestamp.parse("2026-03-02T10:15:00.123Z")
    == Error("expected YYYY-MM-DDTHH:MM:SSZ")
  // Rejects invalid leap date
  assert timestamp.parse("2025-02-29T00:00:00Z")
    == Error("invalid UTC date or time components")
  let assert Ok(leap) = timestamp.parse("2024-02-29T23:59:59Z")
  assert timestamp.to_rfc3339_utc(timestamp.add_seconds(leap, 1))
    == "2024-03-01T00:00:00Z"
}

pub fn europe_london_dst_transitions_test() {
  // Winter (GMT = UTC+0): 2026-03-03 20:00 Europe/London -> 20:00:00Z
  let assert Ok(winter_day) = calendar.parse("2026-03-03")
  let assert Ok(winter_ts) =
    calendar.local_to_utc(calendar.EuropeLondon, winter_day, 20, 0, 0)
  assert timestamp.to_rfc3339_utc(winter_ts) == "2026-03-03T20:00:00Z"

  // Summer (BST = UTC+1): 2026-07-15 20:00 Europe/London -> 19:00:00Z
  let assert Ok(summer_day) = calendar.parse("2026-07-15")
  let assert Ok(summer_ts) =
    calendar.local_to_utc(calendar.EuropeLondon, summer_day, 20, 0, 0)
  assert timestamp.to_rfc3339_utc(summer_ts) == "2026-07-15T19:00:00Z"

  // Spring forward 2026-03-29 (last Sunday of March): 20:00 local is already BST -> 19:00:00Z
  let assert Ok(spring_day) = calendar.parse("2026-03-29")
  let assert Ok(spring_ts) =
    calendar.local_to_utc(calendar.EuropeLondon, spring_day, 20, 0, 0)
  assert timestamp.to_rfc3339_utc(spring_ts) == "2026-03-29T19:00:00Z"

  // Fall back 2026-10-25 (last Sunday of October): 20:00 local is back to GMT -> 20:00:00Z
  let assert Ok(fall_day) = calendar.parse("2026-10-25")
  let assert Ok(fall_ts) =
    calendar.local_to_utc(calendar.EuropeLondon, fall_day, 20, 0, 0)
  assert timestamp.to_rfc3339_utc(fall_ts) == "2026-10-25T20:00:00Z"

  // Local time formatting in GMT vs BST
  assert calendar.format_local(calendar.EuropeLondon, winter_ts)
    == "2026-03-03 20:00:00 GMT"
  assert calendar.format_local(calendar.EuropeLondon, summer_ts)
    == "2026-07-15 20:00:00 BST"
}

pub fn adjustable_clock_test() {
  let assert Ok(t0) = timestamp.parse("2026-03-02T10:00:00Z")
  let handle = clock.adjustable(t0)
  let c = clock.as_clock(handle)
  assert c.now() == t0
  let t1 = clock.advance_seconds(handle, 60)
  assert timestamp.to_rfc3339_utc(t1) == "2026-03-02T10:01:00Z"
  assert c.now() == t1
}

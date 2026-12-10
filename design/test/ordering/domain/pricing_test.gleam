import ordering/domain/pricing
import ordering/domain/types.{
  PickedGrams, PickedPieces, RequestedGrams, RequestedPieces,
}
import timekit/calendar
import timekit/timestamp

pub fn worked_example_pricing_and_largest_remainder_test() {
  // PEAR-CONF 500g @ 201, APPL-GALA 500g @ 201, OIL-OLIV-1L 2pcs @ 890
  let est_mc = [
    pricing.exact_requested_millicents(201, RequestedGrams(500)),
    pricing.exact_requested_millicents(201, RequestedGrams(500)),
    pricing.exact_requested_millicents(890, RequestedPieces(2)),
  ]
  assert est_mc == [100_500, 100_500, 1_780_000]
  assert pricing.allocate_line_amounts(est_mc) == #(1981, [101, 100, 1780])
  assert pricing.delivery_fee_cents(1981) == 490
  assert pricing.delivery_fee_cents(3999) == 490
  assert pricing.delivery_fee_cents(4000) == 0

  // Maximum total with 10% weight tolerance (550g each)
  let max_mc =
    pricing.exact_maximum_millicents(201, RequestedGrams(500))
    + pricing.exact_maximum_millicents(201, RequestedGrams(500))
    + pricing.exact_maximum_millicents(890, RequestedPieces(2))
  assert max_mc == 2_001_100
  assert pricing.round_half_up_cents(max_mc) == 2001

  // Final total for picked 540g, 0g, 2pcs
  let final_mc = [
    pricing.exact_picked_millicents(201, PickedGrams(540)),
    pricing.exact_picked_millicents(201, PickedGrams(0)),
    pricing.exact_picked_millicents(890, PickedPieces(2)),
  ]
  assert pricing.allocate_line_amounts(final_mc) == #(1889, [109, 0, 1780])
}

pub fn cut_off_respects_europe_london_dst_test() {
  let assert Ok(winter_delivery) = calendar.parse("2026-03-04")
  assert timestamp.to_rfc3339_utc(pricing.order_cut_off(winter_delivery))
    == "2026-03-03T20:00:00Z"

  let assert Ok(summer_delivery) = calendar.parse("2026-07-16")
  assert timestamp.to_rfc3339_utc(pricing.order_cut_off(summer_delivery))
    == "2026-07-15T19:00:00Z"
}

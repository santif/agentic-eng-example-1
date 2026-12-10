//// Pure pricing, weight-tolerance, largest-remainder cent allocation, and cut-off rules.
//// @implements BR-ORD-007, BR-ORD-008, BR-ORD-009, BR-ORD-010, BR-ORD-011, BR-ORD-012, BR-ORD-013, BR-ORD-014, BR-ORD-015, BR-ORD-016, BR-SHP-003, ADR-0009, ADR-0011

import gleam/int
import gleam/list
import gleam/order.{Eq, Gt, Lt}
import ordering/domain/types.{
  type PickedQuantity, type RequestedQuantity, PickedGrams, PickedPieces,
  RequestedGrams, RequestedPieces,
}
import timekit/calendar.{type Date, EuropeLondon}
import timekit/timestamp.{type Timestamp}

pub const minimum_order_value_cents = 1500

pub const free_delivery_threshold_cents = 4000

pub const standard_delivery_fee_cents = 490

/// Computes the order cut-off (BR-ORD-007, ADR-0011): 20:00 Europe/London on the day before delivery_date.
pub fn order_cut_off(delivery_date: Date) -> Timestamp {
  let prev = calendar.previous_day(delivery_date)
  let assert Ok(ts) = calendar.local_to_utc(EuropeLondon, prev, 20, 0, 0)
  ts
}

/// Computes the 10% weight tolerance upper bound in grams for a requested weight (BR-SHP-003, ADR-0009).
/// Since valid requested weights are multiples of 50 g, `grams + grams / 10` is exact.
pub fn upper_weight_limit_grams(requested_grams: Int) -> Int {
  requested_grams + requested_grams / 10
}

/// Exact line amount in millicents (thousandths of a cent) for a requested quantity (BR-ORD-010).
/// Weighed: `price_cents_per_kg * grams` millicents (= `price_cents * grams / 1000` cents).
/// Unit: `price_cents_per_piece * pieces * 1000` millicents.
pub fn exact_requested_millicents(
  agreed_price_cents: Int,
  qty: RequestedQuantity,
) -> Int {
  case qty {
    RequestedGrams(grams) -> agreed_price_cents * grams
    RequestedPieces(pieces) -> agreed_price_cents * pieces * 1000
  }
}

/// Exact maximum line amount in millicents using upper weight limit for weighed lines (BR-ORD-015).
pub fn exact_maximum_millicents(
  agreed_price_cents: Int,
  qty: RequestedQuantity,
) -> Int {
  case qty {
    RequestedGrams(grams) ->
      agreed_price_cents * upper_weight_limit_grams(grams)
    RequestedPieces(pieces) -> agreed_price_cents * pieces * 1000
  }
}

/// Exact final line amount in millicents for a picked quantity (BR-ORD-010, BR-ORD-016).
pub fn exact_picked_millicents(
  agreed_price_cents: Int,
  qty: PickedQuantity,
) -> Int {
  case qty {
    PickedGrams(grams) -> agreed_price_cents * grams
    PickedPieces(pieces) -> agreed_price_cents * pieces * 1000
  }
}

/// Rounds a non-negative millicent total half-up to whole cents (BR-ORD-011).
pub fn round_half_up_cents(total_millicents: Int) -> Int {
  { total_millicents + 500 } / 1000
}

/// Allocates whole-cent line amounts summing exactly to `merchandise_total_cents` using
/// largest-remainder allocation with ordinal-position tie-breaking (BR-ORD-011, BR-ORD-012).
/// Returns `#(merchandise_total_cents, allocated_line_cents)`.
pub fn allocate_line_amounts(exact_millicents: List(Int)) -> #(Int, List(Int)) {
  let sum_millicents = list.fold(exact_millicents, 0, int.add)
  let target_total = round_half_up_cents(sum_millicents)

  let indexed =
    list.index_map(exact_millicents, fn(mc, idx) {
      #(idx, mc / 1000, mc % 1000)
    })
  let floor_sum = list.fold(indexed, 0, fn(acc, item) { acc + item.1 })
  let extra_cents = target_total - floor_sum

  // Sort by remainder descending, then original index ascending (BR-ORD-012 tie-breaker)
  let ranked =
    list.sort(indexed, fn(a, b) {
      case int.compare(b.2, a.2) {
        Eq -> int.compare(a.0, b.0)
        Lt -> Lt
        Gt -> Gt
      }
    })

  let bonus_indices =
    ranked
    |> list.take(extra_cents)
    |> list.map(fn(item) { item.0 })

  let allocated =
    list.map(indexed, fn(item) {
      case list.contains(bonus_indices, item.0) {
        True -> item.1 + 1
        False -> item.1
      }
    })

  #(target_total, allocated)
}

/// Delivery fee rule (BR-ORD-014): 490 cents below 4000 cents estimated merchandise total, else 0.
pub fn delivery_fee_cents(estimated_merchandise_total_cents: Int) -> Int {
  case estimated_merchandise_total_cents < free_delivery_threshold_cents {
    True -> standard_delivery_fee_cents
    False -> 0
  }
}

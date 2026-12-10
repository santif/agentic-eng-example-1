//! Exact rational pricing, half-up rounding, largest-remainder line allocation,
//! delivery fee, and Shop-time cut-off calculations.
//! @implements BR-ORD-007, BR-ORD-008, BR-ORD-009, BR-ORD-010, BR-ORD-011, BR-ORD-012, BR-ORD-013, BR-ORD-014, BR-ORD-015, BR-ORD-016, BR-SHP-003, ADR-0009, ADR-0011

use chrono::{DateTime, Duration, NaiveDate, Utc};
use chrono_tz::Europe::London;

use crate::types::{PickedQuantity, RequestedQuantity};

pub const MINIMUM_ORDER_VALUE_CENTS: i64 = 1_500;
pub const FREE_DELIVERY_THRESHOLD_CENTS: i64 = 4_000;
pub const STANDARD_DELIVERY_FEE_CENTS: i64 = 490;

/// Computes `order cut-off` as 20:00 Europe/London (Shop time) on the day before `delivery_date`.
pub fn order_cut_off(delivery_date: NaiveDate) -> DateTime<Utc> {
    let prev = delivery_date - Duration::days(1);
    clock::local_wall_time_to_utc(London, prev, 20, 0)
}

/// Computes exact line amount in millicents (`1 cent = 1,000 millicents`).
pub fn exact_requested_millicents(agreed_price_cents: i64, qty: RequestedQuantity) -> i128 {
    match qty {
        RequestedQuantity::Grams(g) => i128::from(agreed_price_cents) * i128::from(g),
        RequestedQuantity::Pieces(p) => i128::from(agreed_price_cents) * i128::from(p) * 1_000,
    }
}

pub fn exact_picked_millicents(agreed_price_cents: i64, qty: PickedQuantity) -> i128 {
    match qty {
        PickedQuantity::Grams(g) => i128::from(agreed_price_cents) * i128::from(g),
        PickedQuantity::Pieces(p) => i128::from(agreed_price_cents) * i128::from(p) * 1_000,
    }
}

/// Computes maximum line amount in millicents using +10% upper weight limit for weighed lines.
pub fn exact_maximum_millicents(agreed_price_cents: i64, qty: RequestedQuantity) -> i128 {
    match qty {
        RequestedQuantity::Grams(g) => {
            let upper = i128::from(g) + i128::from(g) / 10;
            i128::from(agreed_price_cents) * upper
        }
        RequestedQuantity::Pieces(p) => i128::from(agreed_price_cents) * i128::from(p) * 1_000,
    }
}

/// Rounds exact non-negative millicents to whole cents using half-up (`>= 500` rounds up).
pub fn round_half_up_cents(millicents: i128) -> i64 {
    ((millicents + 500) / 1_000) as i64
}

/// Allocates rounded merchandise total across lines via Hamilton / largest-remainder method,
/// breaking equal remainder ties by ascending line position (BR-ORD-012).
pub fn allocate_line_amounts(exact_lines_millicents: &[i128]) -> (i64, Vec<i64>) {
    let total_mc: i128 = exact_lines_millicents.iter().copied().sum();
    let total_cents = round_half_up_cents(total_mc);
    let mut floors: Vec<i64> = exact_lines_millicents
        .iter()
        .map(|&mc| (mc / 1_000) as i64)
        .collect();
    let floor_sum: i64 = floors.iter().copied().sum();
    let remainder_cents = (total_cents - floor_sum).max(0) as usize;

    let mut ranked: Vec<(usize, i128)> = exact_lines_millicents
        .iter()
        .enumerate()
        .map(|(idx, &mc)| (idx, mc % 1_000))
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    for &(idx, _) in ranked.iter().take(remainder_cents) {
        floors[idx] += 1;
    }

    (total_cents, floors)
}

/// Computes delivery fee from estimated merchandise total (BR-ORD-014).
pub fn delivery_fee_cents(estimated_merchandise_total_cents: i64) -> i64 {
    if estimated_merchandise_total_cents >= FREE_DELIVERY_THRESHOLD_CENTS {
        0
    } else {
        STANDARD_DELIVERY_FEE_CENTS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worked_example_pricing_allocation_and_dst_cutoff() {
        // BR-ORD-007 winter & summer cut-offs
        assert_eq!(
            clock::format_rfc3339_utc(order_cut_off(NaiveDate::from_ymd_opt(2026, 3, 4).unwrap())),
            "2026-03-03T20:00:00Z"
        );
        assert_eq!(
            clock::format_rfc3339_utc(order_cut_off(NaiveDate::from_ymd_opt(2026, 7, 16).unwrap())),
            "2026-07-15T19:00:00Z"
        );

        // BR-ORD-010/011/012 worked example estimation & finalization
        let est = [
            exact_requested_millicents(201, RequestedQuantity::Grams(500)),
            exact_requested_millicents(201, RequestedQuantity::Grams(500)),
            exact_requested_millicents(890, RequestedQuantity::Pieces(2)),
        ];
        assert_eq!(allocate_line_amounts(&est), (1981, vec![101, 100, 1780]));

        let fin = [
            exact_picked_millicents(201, PickedQuantity::Grams(540)),
            exact_picked_millicents(201, PickedQuantity::Grams(0)),
            exact_picked_millicents(890, PickedQuantity::Pieces(2)),
        ];
        assert_eq!(allocate_line_amounts(&fin), (1889, vec![109, 0, 1780]));

        // BR-ORD-012 three-way tie
        assert_eq!(
            allocate_line_amounts(&[33_400, 33_400, 33_400]),
            (100, vec![34, 33, 33])
        );

        // BR-ORD-014 exact threshold
        assert_eq!(delivery_fee_cents(3999), 490);
        assert_eq!(delivery_fee_cents(4000), 0);
    }
}

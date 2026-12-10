//! Canonical SHA-256 request fingerprint for Shipping commands.
//! @implements BR-GEN-001, ADR-0003

use shipping_domain::shipment::{PickLineInput, Quantity};
use workflow::fingerprint::{self, CanonicalValue};

/// Canonical SHA-256 fingerprint for `pick-shipment` (includes `order_number`, lines sorted by `product_code`).
pub fn pick_shipment(order_number: &str, lines: &[PickLineInput]) -> String {
    let mut sorted = lines.to_vec();
    sorted.sort_by(|a, b| a.product_code.cmp(&b.product_code));
    let encoded_lines = sorted
        .into_iter()
        .map(|l| {
            let qty_val = match l.picked_quantity {
                Quantity::Grams(g) => {
                    CanonicalValue::obj(vec![("grams", CanonicalValue::Int(i64::from(g)))])
                }
                Quantity::Pieces(p) => {
                    CanonicalValue::obj(vec![("pieces", CanonicalValue::Int(i64::from(p)))])
                }
            };
            CanonicalValue::obj(vec![
                ("product_code", CanonicalValue::Str(l.product_code)),
                ("picked_quantity", qty_val),
            ])
        })
        .collect();

    fingerprint::digest(
        "pick-shipment",
        vec![
            ("order_number", CanonicalValue::str_val(order_number)),
            ("lines", CanonicalValue::List(encoded_lines)),
        ],
    )
}

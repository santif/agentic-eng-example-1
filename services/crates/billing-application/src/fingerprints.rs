//! Canonical SHA-256 request fingerprint for Billing commands.
//! @implements BR-GEN-001, ADR-0003

use workflow::fingerprint::{self, CanonicalValue};

pub fn pay_for_order(order_number: &str, payment_method: &str) -> String {
    fingerprint::digest(
        "pay-for-order",
        vec![
            ("order_number", CanonicalValue::str_val(order_number)),
            ("payment_method", CanonicalValue::str_val(payment_method)),
        ],
    )
}

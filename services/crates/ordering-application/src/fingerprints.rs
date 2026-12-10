//! Canonical SHA-256 request fingerprints for Ordering commands.
//! @implements BR-GEN-001, ADR-0003

use chrono::NaiveDate;
use ordering_domain::order::OrderLineInput;
use ordering_domain::types::{DeliveryAddress, RequestedQuantity};
use workflow::fingerprint::{self, CanonicalValue};

/// Line order is preserved because BR-ORD-012 breaks equal remainder ties by ordinal position.
/// Optional delivery_note is omitted from the fingerprint when absent (`None`) so retries of
/// earlier requests without a note (or with explicit `null`) produce the identical SHA-256 digest.
pub fn place_order(
    delivery_date: NaiveDate,
    delivery_address: &DeliveryAddress,
    delivery_note: Option<&str>,
    lines: &[OrderLineInput],
) -> String {
    let encoded_lines = lines
        .iter()
        .map(|l| {
            let qty_val = match l.requested_quantity {
                RequestedQuantity::Grams(g) => {
                    CanonicalValue::obj(vec![("grams", CanonicalValue::Int(i64::from(g)))])
                }
                RequestedQuantity::Pieces(p) => {
                    CanonicalValue::obj(vec![("pieces", CanonicalValue::Int(i64::from(p)))])
                }
            };
            CanonicalValue::obj(vec![
                ("product_code", CanonicalValue::str_val(&l.product_code)),
                ("requested_quantity", qty_val),
            ])
        })
        .collect();

    let mut fields = vec![
        (
            "delivery_date",
            CanonicalValue::Str(delivery_date.format("%Y-%m-%d").to_string()),
        ),
        (
            "delivery_address",
            CanonicalValue::obj(vec![
                (
                    "recipient_name",
                    CanonicalValue::str_val(&delivery_address.recipient_name),
                ),
                (
                    "street_and_number",
                    CanonicalValue::str_val(&delivery_address.street_and_number),
                ),
                ("city", CanonicalValue::str_val(&delivery_address.city)),
                (
                    "postcode",
                    CanonicalValue::str_val(&delivery_address.postcode),
                ),
            ]),
        ),
        ("lines", CanonicalValue::List(encoded_lines)),
    ];
    if let Some(note) = delivery_note {
        fields.push(("delivery_note", CanonicalValue::str_val(note)));
    }
    fingerprint::digest("place-order", fields)
}

pub fn cancel_order(order_number: &str) -> String {
    fingerprint::digest(
        "cancel-order",
        vec![("order_number", CanonicalValue::str_val(order_number))],
    )
}

pub fn request_line_refund(order_number: &str, product_code: &str, reason: &str) -> String {
    fingerprint::digest(
        "request-line-refund",
        vec![
            ("order_number", CanonicalValue::str_val(order_number)),
            ("product_code", CanonicalValue::str_val(product_code)),
            ("reason", CanonicalValue::str_val(reason)),
        ],
    )
}

pub fn add_product(code: &str, name: &str, selling_method: &str, price_cents: i64) -> String {
    fingerprint::digest(
        "add-product",
        vec![
            ("code", CanonicalValue::str_val(code)),
            ("name", CanonicalValue::str_val(name)),
            ("selling_method", CanonicalValue::str_val(selling_method)),
            ("price_cents", CanonicalValue::Int(price_cents)),
        ],
    )
}

pub fn set_product_price(code: &str, price_cents: i64) -> String {
    fingerprint::digest(
        "set-product-price",
        vec![
            ("code", CanonicalValue::str_val(code)),
            ("price_cents", CanonicalValue::Int(price_cents)),
        ],
    )
}

pub fn change_offer_status(code: &str, offer_status: &str) -> String {
    fingerprint::digest(
        "change-offer-status",
        vec![
            ("code", CanonicalValue::str_val(code)),
            ("offer_status", CanonicalValue::str_val(offer_status)),
        ],
    )
}

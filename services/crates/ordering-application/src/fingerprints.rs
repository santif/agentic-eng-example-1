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

#[cfg(test)]
mod tests {
    use super::*;

    /// Pins the exact SHA-256 hex fingerprint produced by the pre-delivery-note
    /// `phase/6-skills` code for an order without `delivery_note`, ensuring
    /// omitted and explicit-null retries never conflict with HTTP 409 (BR-GEN-001, ADR-0003).
    #[test]
    fn place_order_without_delivery_note_matches_phase_6_skills_literal_fingerprint() {
        const PHASE_6_SKILLS_FINGERPRINT: &str =
            "4804e1177478fe7de2931b771e8d1ebeb6d54fa89d0fdf6afb8afca945018503";

        let delivery_date = NaiveDate::from_ymd_opt(2026, 3, 4).unwrap();
        let address = DeliveryAddress {
            recipient_name: "Ada Lovelace".to_owned(),
            street_and_number: "12 High St".to_owned(),
            city: "London".to_owned(),
            postcode: "SW1A 1AA".to_owned(),
        };
        let lines = vec![
            OrderLineInput {
                product_code: "PEAR-CONF".to_owned(),
                requested_quantity: RequestedQuantity::Grams(500),
            },
            OrderLineInput {
                product_code: "APPL-GALA".to_owned(),
                requested_quantity: RequestedQuantity::Grams(500),
            },
            OrderLineInput {
                product_code: "OIL-OLIV-1L".to_owned(),
                requested_quantity: RequestedQuantity::Pieces(2),
            },
        ];

        assert_eq!(
            place_order(delivery_date, &address, None, &lines),
            PHASE_6_SKILLS_FINGERPRINT
        );
        assert_ne!(
            place_order(
                delivery_date,
                &address,
                Some("Leave by the back gate"),
                &lines,
            ),
            PHASE_6_SKILLS_FINGERPRINT
        );
    }
}

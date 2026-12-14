//! Deterministic Ordering & General business rule example verification
//! (BR-GEN-001..004 + BR-ORD-001..030, 143 rows).
//! @implements ADR-0010, BR-GEN-001, BR-GEN-002, BR-GEN-003, BR-GEN-004, BR-ORD-001, BR-ORD-002, BR-ORD-003, BR-ORD-004, BR-ORD-005, BR-ORD-006, BR-ORD-007, BR-ORD-008, BR-ORD-009, BR-ORD-010, BR-ORD-011, BR-ORD-012, BR-ORD-013, BR-ORD-014, BR-ORD-015, BR-ORD-016, BR-ORD-017, BR-ORD-018, BR-ORD-019, BR-ORD-020, BR-ORD-021, BR-ORD-022, BR-ORD-023, BR-ORD-024, BR-ORD-025, BR-ORD-026, BR-ORD-027, BR-ORD-028, BR-ORD-029, BR-ORD-030

use std::collections::HashMap;

use billing_domain::payment::{self, AttemptRefusal, ProviderReply};
use ordering_domain::catalogue::{self, CatalogueRefusal};
use ordering_domain::order::{
    self, CancelRefusal, LineRefundRefusal, Order, OrderLineInput, OrderStage, OrderingEvent,
    PlacementRefusal, PlacementViolation,
};
use ordering_domain::pricing;
use ordering_domain::queries::{
    CatalogueProductsQuery, CatalogueProductsRefusal, CustomerOrdersQuery, CustomerOrdersRefusal,
    OfferedCatalogueQuery, OfferedCatalogueRefusal, PageLimitOutOfBounds, PageSize,
    browse_offered_catalogue, list_catalogue_products, list_customer_orders,
};
use ordering_domain::types::{
    self, CancellationReason, DeliveryAddress, FailureReason, OfferStatus, PaymentDisplayStatus,
    PaymentFacts, PickedQuantity, Product, RequestedQuantity, SellingMethod,
};
use shipping_domain::shipment::{
    self, DeliveryAddress as ShpAddress, DispatchError, DispatchRefusal, PickLineInput, Quantity,
    SellingMethod as ShpMethod, ShipmentLine,
};
use workflow::command;
use workflow::fingerprint::{CanonicalValue, encode_canonical, sha256_hex};

use crate::{RuleOutcome, d, ensure, rule, ts};

fn addr() -> DeliveryAddress {
    DeliveryAddress {
        recipient_name: "Ada Lovelace".to_owned(),
        street_and_number: "12 High St".to_owned(),
        city: "London".to_owned(),
        postcode: "SW1A 1AA".to_owned(),
    }
}

fn address_filled_with(value: &str) -> DeliveryAddress {
    DeliveryAddress {
        recipient_name: value.to_owned(),
        street_and_number: value.to_owned(),
        city: value.to_owned(),
        postcode: value.to_owned(),
    }
}

fn cat() -> HashMap<String, Product> {
    let p = |code: &str, name: &str, method: SellingMethod, price: i64| {
        (
            code.to_owned(),
            Product {
                code: code.to_owned(),
                version: 1,
                name: name.to_owned(),
                selling_method: method,
                price_cents: price,
                offer_status: OfferStatus::OnOffer,
            },
        )
    };
    HashMap::from([
        p("PEAR-CONF", "Conference pears", SellingMethod::Weighed, 201),
        p("APPL-GALA", "Gala apples", SellingMethod::Weighed, 201),
        p("OIL-OLIV-1L", "Olive oil", SellingMethod::Unit, 890),
        p("TRUF-GOLD", "Truffles", SellingMethod::Unit, 450),
        p("ITEM-1500", "Item 15.00", SellingMethod::Unit, 1500),
        p("ITEM-1499", "Item 14.99", SellingMethod::Unit, 1499),
        p("BULK-200", "Bulk 2.00/kg", SellingMethod::Weighed, 200),
        p("PENNY-W", "Penny weighed", SellingMethod::Weighed, 1),
        p("ITEM-4000", "Item 40.00", SellingMethod::Unit, 4000),
    ])
}

fn line(code: &str, qty: RequestedQuantity) -> OrderLineInput {
    OrderLineInput {
        product_code: code.to_owned(),
        requested_quantity: qty,
    }
}

fn picked_map(pairs: &[(&str, PickedQuantity)]) -> HashMap<String, PickedQuantity> {
    pairs.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect()
}

fn place_worked_order() -> Order {
    order::place(
        "O-1001".to_owned(),
        "CUST-1".to_owned(),
        "ada@example.com".to_owned(),
        d("2026-03-04"),
        addr(),
        None,
        &[
            line("PEAR-CONF", RequestedQuantity::Grams(500)),
            line("APPL-GALA", RequestedQuantity::Grams(500)),
            line("OIL-OLIV-1L", RequestedQuantity::Pieces(2)),
        ],
        &cat(),
        ts("2026-03-02T10:15:00Z"),
    )
    .expect("worked order")
    .0
}

fn dispatched_four_line_order() -> Order {
    let (placed, _) = order::place(
        "O-1001".to_owned(),
        "CUST-1".to_owned(),
        "ada@example.com".to_owned(),
        d("2026-03-04"),
        addr(),
        None,
        &[
            line("PEAR-CONF", RequestedQuantity::Grams(500)),
            line("APPL-GALA", RequestedQuantity::Grams(500)),
            line("OIL-OLIV-1L", RequestedQuantity::Pieces(2)),
            line("TRUF-GOLD", RequestedQuantity::Pieces(1)),
        ],
        &cat(),
        ts("2026-03-02T10:15:00Z"),
    )
    .expect("place 4-line");
    let (conf, _) = order::confirm(&placed, 2941, ts("2026-03-02T10:17:00Z"));
    let (fin, _) = order::finalize_total(
        &conf,
        &picked_map(&[
            ("PEAR-CONF", PickedQuantity::Grams(540)),
            ("APPL-GALA", PickedQuantity::Grams(0)),
            ("OIL-OLIV-1L", PickedQuantity::Pieces(2)),
            ("TRUF-GOLD", PickedQuantity::Pieces(1)),
        ]),
        ts("2026-03-04T07:40:00Z"),
    );
    order::record_dispatch(
        &fin,
        "C-1".to_owned(),
        "TRACK-22".to_owned(),
        ts("2026-03-04T08:30:00Z"),
        ts("2026-03-04T08:30:00Z"),
    )
}

fn delivered_four_line_order() -> Order {
    let disp = dispatched_four_line_order();
    order::record_delivery(
        &disp,
        ts("2026-03-04T11:20:00Z"),
        ts("2026-03-04T11:20:00Z"),
    )
}

fn dispatched_sample_shipment() -> shipment::Shipment {
    let s = shipment::create_shipment(
        "O-1001".to_owned(),
        d("2026-03-04"),
        ts("2026-03-03T20:00:00Z"),
        ShpAddress {
            recipient_name: "Ada".to_owned(),
            street_and_number: "12 High St".to_owned(),
            city: "London".to_owned(),
            postcode: "SW1A 1AA".to_owned(),
        },
        None,
        vec![ShipmentLine {
            product_code: "PEAR-CONF".to_owned(),
            product_name: "Pears".to_owned(),
            selling_method: ShpMethod::Weighed,
            requested_quantity: Quantity::Grams(500),
            picked_quantity: None,
        }],
    );
    let (picked, _) = shipment::pick(
        Some(&s),
        &[PickLineInput {
            product_code: "PEAR-CONF".to_owned(),
            picked_quantity: Quantity::Grams(500),
        }],
        ts("2026-03-04T07:40:00Z"),
    )
    .expect("pick");
    shipment::dispatch(
        Some(&picked),
        "C-1",
        "TRACK-22",
        ts("2026-03-04T08:30:00Z"),
        false,
        ts("2026-03-04T08:30:00Z"),
    )
    .expect("dispatch")
    .0
}

pub(crate) fn run_rules() -> Vec<RuleOutcome> {
    vec![
        // BR-GEN-001: 7 rows
        rule("BR-GEN-001", |r| {
            let fp_500 = sha256_hex(&encode_canonical(&CanonicalValue::obj(vec![
                ("product_code", CanonicalValue::str_val("PEAR-CONF")),
                ("grams", CanonicalValue::Int(500)),
            ])));
            let fp_600 = sha256_hex(&encode_canonical(&CanonicalValue::obj(vec![
                ("product_code", CanonicalValue::str_val("PEAR-CONF")),
                ("grams", CanonicalValue::Int(600)),
            ])));
            r.row(1, "| `REQ-100`: `500 g` pears | `REQ-100`: `500 g` pears | original order returned; state preserved |", || {
                ensure!(
                    command::check_journal(
                        Some((fp_500.clone(), "O-1001")),
                        &fp_500,
                        "request-identifier-conflict",
                    ) == Ok(Some("O-1001")),
                    "identical REQ-100 replays original order"
                );
                Ok(())
            });
            r.row(2, "| `REQ-100`: `500 g` pears | `REQ-100`: `600 g` pears | refused (request identifier conflict) |", || {
                ensure!(
                    command::check_journal(
                        Some((fp_500.clone(), "O-1001")),
                        &fp_600,
                        "request-identifier-conflict",
                    ) == Err("request-identifier-conflict"),
                    "differing REQ-100 body returns conflict"
                );
                Ok(())
            });
            r.row(3, "| `UC-002` `REQ-200` (attempt `awaiting reply` → `authorized`) | `REQ-200` identical request details | current attempt status returned (`processing`, then `authorized`); single provider instruction |", || {
                let opened = payment::open_payment(
                    "O-1001".to_owned(),
                    "CUST-1".to_owned(),
                    2491,
                    ts("2026-03-03T20:00:00Z"),
                );
                let (aw, instr) = payment::initiate_attempt(
                    Some(&opened),
                    "CUST-1",
                    "pm-1",
                    ts("2026-03-02T10:16:00Z"),
                    60,
                )
                .map_err(|e| format!("{e:?}"))?;
                ensure!(
                    aw.summary_for_attempt(instr.id()).attempt_status == "processing",
                    "replay while awaiting reply returns processing"
                );
                let settled = payment::settle_attempt_reply(
                    &aw,
                    &ProviderReply::Accepted,
                    ts("2026-03-02T10:16:05Z"),
                    10,
                )
                .payment;
                ensure!(
                    settled.summary_for_attempt(instr.id()).attempt_status == "authorized"
                        && settled.attempts.len() == 1,
                    "replay after settlement returns authorized with single attempt"
                );
                Ok(())
            });
            r.row(4, "| `UC-002` `REQ-201` (retryable refusal in extension 2a) | `REQ-201` after `BIL-R001` opens payment | processed normally as a fresh attempt |", || {
                ensure!(
                    payment::initiate_attempt(
                        None,
                        "CUST-1",
                        "pm-1",
                        ts("2026-03-02T10:15:01Z"),
                        60,
                    ) == Err(AttemptRefusal::PaymentPending),
                    "absent payment produces retryable PaymentPending (not journaled)"
                );
                ensure!(
                    command::check_journal::<&str, &str>(None, &fp_500, "conflict") == Ok(None),
                    "unrecorded retryable refusal leaves REQ-201 fresh"
                );
                let opened = payment::open_payment(
                    "O-1001".to_owned(),
                    "CUST-1".to_owned(),
                    2491,
                    ts("2026-03-03T20:00:00Z"),
                );
                ensure!(
                    payment::initiate_attempt(
                        Some(&opened),
                        "CUST-1",
                        "pm-1",
                        ts("2026-03-02T10:15:02Z"),
                        60,
                    )
                    .is_ok(),
                    "subsequent REQ-201 after BIL-R001 processes freshly"
                );
                Ok(())
            });
            r.row(5, "| Dispatch `O-1001`, `C-1`, `TRACK-22`, handover `08:30` | Dispatch `O-1001`, `C-1`, `TRACK-22`, handover `08:30` | original acceptance returned; state preserved |", || {
                let disp = dispatched_sample_shipment();
                let (same, evt) = shipment::dispatch(
                    Some(&disp),
                    "C-1",
                    "TRACK-22",
                    ts("2026-03-04T08:30:00Z"),
                    false,
                    ts("2026-03-04T08:35:00Z"),
                )
                .map_err(|e| format!("{e:?}"))?;
                ensure!(
                    same == disp && evt.is_none(),
                    "identical dispatch replays cleanly"
                );
                Ok(())
            });
            r.row(6, "| Dispatch `O-1001`, `C-1`, `TRACK-22`, handover `08:30` | Dispatch `O-1001`, `C-1`, `TRACK-23`, handover `08:30` | refused (dispatch conflict: tracking number) |", || {
                let disp = dispatched_sample_shipment();
                ensure!(
                    matches!(
                        shipment::dispatch(
                            Some(&disp),
                            "C-1",
                            "TRACK-23",
                            ts("2026-03-04T08:30:00Z"),
                            false,
                            ts("2026-03-04T08:35:00Z"),
                        ),
                        Err(DispatchError {
                            refusal: DispatchRefusal::DispatchConflict,
                            ..
                        })
                    ),
                    "differing tracking number -> DispatchConflict"
                );
                Ok(())
            });
            r.row(7, "| Dispatch `O-1001`, `C-1`, `TRACK-22`, handover `08:30` | Dispatch `O-1001`, `C-1`, `TRACK-22`, handover `08:45` | refused (dispatch conflict: handover timestamp) |", || {
                let disp = dispatched_sample_shipment();
                ensure!(
                    matches!(
                        shipment::dispatch(
                            Some(&disp),
                            "C-1",
                            "TRACK-22",
                            ts("2026-03-04T08:45:00Z"),
                            false,
                            ts("2026-03-04T08:50:00Z"),
                        ),
                        Err(DispatchError {
                            refusal: DispatchRefusal::DispatchConflict,
                            ..
                        })
                    ),
                    "differing handover timestamp -> DispatchConflict"
                );
                Ok(())
            });
        }),
        // BR-GEN-002: 2 rows
        rule("BR-GEN-002", |r| {
            r.row(
                1,
                "| Customer `CUST-1` | Customer `CUST-1` | allowed |",
                || {
                    let ord = place_worked_order();
                    ensure!(
                        order::cancel(Some(&ord), "CUST-1", ts("2026-03-02T10:20:00Z")).is_ok(),
                        "owner CUST-1 allowed"
                    );
                    Ok(())
                },
            );
            r.row(2, "| Customer `CUST-1` | Customer `CUST-2` | refused (uniform order-ownership refusal) |", || {
                let ord = place_worked_order();
                ensure!(
                    order::cancel(Some(&ord), "CUST-2", ts("2026-03-02T10:20:00Z"))
                        == Err(CancelRefusal::OrderNotFound),
                    "non-owner CUST-2 receives uniform OrderNotFound"
                );
                Ok(())
            });
        }),
        // BR-ORD-001: 4 rows
        rule("BR-ORD-001", |r| {
            r.row(1, "| `0.01` (1 cent) | allowed |", || {
                ensure!(
                    catalogue::add_product(None, "P-1", "Penny", "unit", 1).is_ok(),
                    "1c allowed"
                );
                Ok(())
            });
            r.row(2, "| `2.01` (201 cents) | allowed |", || {
                ensure!(
                    catalogue::add_product(None, "PEAR", "Pears", "weighed", 201).is_ok(),
                    "201c allowed"
                );
                Ok(())
            });
            r.row(3, "| `0.00` (0 cents) | refused |", || {
                ensure!(
                    catalogue::add_product(None, "P-0", "Zero", "unit", 0)
                        == Err(CatalogueRefusal::ProductPriceBelowOneCent),
                    "0c refused"
                );
                Ok(())
            });
            r.row(4, "| `-1.00` (-100 cents) | refused |", || {
                ensure!(
                    catalogue::add_product(None, "P-N", "Neg", "unit", -100)
                        == Err(CatalogueRefusal::ProductPriceBelowOneCent),
                    "-100c refused"
                );
                Ok(())
            });
        }),
        // BR-ORD-002: 3 rows
        rule("BR-ORD-002", |r| {
            r.row(1, "| `1` line | allowed |", || {
                ensure!(
                    order::place(
                        "O-1".to_owned(),
                        "CUST-1".to_owned(),
                        "ada@example.com".to_owned(),
                        d("2026-03-04"),
                        addr(),
                        None,
                        &[line("ITEM-1500", RequestedQuantity::Pieces(1))],
                        &cat(),
                        ts("2026-03-02T10:15:00Z"),
                    )
                    .is_ok(),
                    "1 line allowed"
                );
                Ok(())
            });
            r.row(2, "| `3` lines | allowed |", || {
                ensure!(
                    order::place(
                        "O-1".to_owned(),
                        "CUST-1".to_owned(),
                        "ada@example.com".to_owned(),
                        d("2026-03-04"),
                        addr(),
                        None,
                        &[
                            line("PEAR-CONF", RequestedQuantity::Grams(500)),
                            line("APPL-GALA", RequestedQuantity::Grams(500)),
                            line("OIL-OLIV-1L", RequestedQuantity::Pieces(2)),
                        ],
                        &cat(),
                        ts("2026-03-02T10:15:00Z"),
                    )
                    .is_ok(),
                    "3 lines allowed"
                );
                Ok(())
            });
            r.row(3, "| `0` lines (empty list) | refused |", || {
                ensure!(
                    order::place(
                        "O-1".to_owned(),
                        "CUST-1".to_owned(),
                        "ada@example.com".to_owned(),
                        d("2026-03-04"),
                        addr(),
                        None,
                        &[],
                        &cat(),
                        ts("2026-03-02T10:15:00Z"),
                    ) == Err(PlacementRefusal::OrderRequestInvalid(vec![
                        PlacementViolation::NoOrderLine
                    ])),
                    "0 lines refused"
                );
                Ok(())
            });
        }),
        // BR-ORD-003: 2 rows
        rule("BR-ORD-003", |r| {
            r.row(
                1,
                "| `PEAR-CONF`, `APPL-GALA`, `OIL-OLIV-1L` | allowed |",
                || {
                    ensure!(
                        order::place(
                            "O-1".to_owned(),
                            "CUST-1".to_owned(),
                            "ada@example.com".to_owned(),
                            d("2026-03-04"),
                            addr(),
                            None,
                            &[
                                line("PEAR-CONF", RequestedQuantity::Grams(500)),
                                line("APPL-GALA", RequestedQuantity::Grams(500)),
                                line("OIL-OLIV-1L", RequestedQuantity::Pieces(2)),
                            ],
                            &cat(),
                            ts("2026-03-02T10:15:00Z"),
                        )
                        .is_ok(),
                        "distinct codes allowed"
                    );
                    Ok(())
                },
            );
            r.row(
                2,
                "| `PEAR-CONF`, `PEAR-CONF` | refused (duplicate product code) |",
                || {
                    ensure!(
                        order::place(
                            "O-1".to_owned(),
                            "CUST-1".to_owned(),
                            "ada@example.com".to_owned(),
                            d("2026-03-04"),
                            addr(),
                            None,
                            &[
                                line("PEAR-CONF", RequestedQuantity::Grams(500)),
                                line("PEAR-CONF", RequestedQuantity::Grams(500)),
                            ],
                            &cat(),
                            ts("2026-03-02T10:15:00Z"),
                        ) == Err(PlacementRefusal::OrderRequestInvalid(vec![
                            PlacementViolation::ProductRepeated("PEAR-CONF".to_owned())
                        ])),
                        "duplicate code refused"
                    );
                    Ok(())
                },
            );
        }),
        // BR-ORD-004: 3 rows
        rule("BR-ORD-004", |r| {
            r.row(1, "| `PEAR-CONF` in status `on offer` | allowed |", || {
                ensure!(
                    order::place(
                        "O-1".to_owned(),
                        "CUST-1".to_owned(),
                        "ada@example.com".to_owned(),
                        d("2026-03-04"),
                        addr(),
                        None,
                        &[
                            line("PEAR-CONF", RequestedQuantity::Grams(500)),
                            line("OIL-OLIV-1L", RequestedQuantity::Pieces(2)),
                        ],
                        &cat(),
                        ts("2026-03-02T10:15:00Z"),
                    )
                    .is_ok(),
                    "on-offer PEAR-CONF allowed"
                );
                Ok(())
            });
            r.row(2, "| `PEAR-CONF` in status `withdrawn` | refused |", || {
                let mut c = cat();
                c.get_mut("PEAR-CONF").unwrap().offer_status = OfferStatus::Withdrawn;
                ensure!(
                    order::place(
                        "O-1".to_owned(),
                        "CUST-1".to_owned(),
                        "ada@example.com".to_owned(),
                        d("2026-03-04"),
                        addr(),
                        None,
                        &[
                            line("PEAR-CONF", RequestedQuantity::Grams(500)),
                            line("OIL-OLIV-1L", RequestedQuantity::Pieces(2)),
                        ],
                        &c,
                        ts("2026-03-02T10:15:00Z"),
                    ) == Err(PlacementRefusal::OrderRequestInvalid(vec![
                        PlacementViolation::ProductNotOnOffer("PEAR-CONF".to_owned())
                    ])),
                    "withdrawn PEAR-CONF refused"
                );
                Ok(())
            });
            r.row(
                3,
                "| `FIG-FRESH` (code distinct from every registered catalogue product) | refused |",
                || {
                    ensure!(
                        order::place(
                            "O-1".to_owned(),
                            "CUST-1".to_owned(),
                            "ada@example.com".to_owned(),
                            d("2026-03-04"),
                            addr(),
                            None,
                            &[
                                line("FIG-FRESH", RequestedQuantity::Pieces(1)),
                                line("ITEM-1500", RequestedQuantity::Pieces(1)),
                            ],
                            &cat(),
                            ts("2026-03-02T10:15:00Z"),
                        ) == Err(PlacementRefusal::OrderRequestInvalid(vec![
                            PlacementViolation::ProductNotOnOffer("FIG-FRESH".to_owned())
                        ])),
                        "unknown FIG-FRESH refused"
                    );
                    Ok(())
                },
            );
        }),
        // BR-ORD-005: 4 rows
        rule("BR-ORD-005", |r| {
            r.row(1, "| `50 g`, `500 g`, `10,000 g` | allowed |", || {
                for g in [50, 500, 10_000] {
                    ensure!(
                        types::is_valid_requested_weight(g),
                        format!("{g}g must be allowed")
                    );
                }
                Ok(())
            });
            r.row(
                2,
                "| `0 g`, `25 g` | refused (below `50 g` minimum) |",
                || {
                    for g in [0, 25] {
                        ensure!(
                            !types::is_valid_requested_weight(g),
                            format!("{g}g below 50g refused")
                        );
                    }
                    Ok(())
                },
            );
            r.row(
                3,
                "| `520 g` | refused (increment requires a multiple of `50 g`) |",
                || {
                    ensure!(
                        !types::is_valid_requested_weight(520),
                        "520g non-multiple of 50g refused"
                    );
                    Ok(())
                },
            );
            r.row(
                4,
                "| `10,050 g` | refused (above `10,000 g` maximum) |",
                || {
                    ensure!(
                        !types::is_valid_requested_weight(10_050),
                        "10050g above 10000g refused"
                    );
                    Ok(())
                },
            );
        }),
        // BR-ORD-006: 3 rows
        rule("BR-ORD-006", |r| {
            r.row(
                1,
                "| `1 piece`, `2 pieces`, `50 pieces` | allowed |",
                || {
                    for p in [1, 2, 50] {
                        ensure!(
                            types::is_valid_requested_pieces(p),
                            format!("{p} pieces allowed")
                        );
                    }
                    Ok(())
                },
            );
            r.row(
                2,
                "| `0 pieces` | refused (below `1`-piece minimum) |",
                || {
                    ensure!(!types::is_valid_requested_pieces(0), "0 pieces refused");
                    Ok(())
                },
            );
            r.row(
                3,
                "| `51 pieces` | refused (above `50`-piece maximum) |",
                || {
                    ensure!(!types::is_valid_requested_pieces(51), "51 pieces refused");
                    Ok(())
                },
            );
        }),
        // BR-ORD-007: 2 rows
        rule("BR-ORD-007", |r| {
            r.row(
                1,
                "| Wednesday 4 March 2026 | Tuesday 3 March 2026, `20:00` |",
                || {
                    ensure!(
                        pricing::order_cut_off(d("2026-03-04")) == ts("2026-03-03T20:00:00Z"),
                        "Wed 4 Mar -> Tue 3 Mar 20:00"
                    );
                    Ok(())
                },
            );
            r.row(
                2,
                "| Monday 9 March 2026 | Sunday 8 March 2026, `20:00` |",
                || {
                    ensure!(
                        pricing::order_cut_off(d("2026-03-09")) == ts("2026-03-08T20:00:00Z"),
                        "Mon 9 Mar -> Sun 8 Mar 20:00"
                    );
                    Ok(())
                },
            );
        }),
        // BR-ORD-008: 4 rows
        rule("BR-ORD-008", |r| {
            let one_line = || vec![line("ITEM-1500", RequestedQuantity::Pieces(1))];
            r.row(
                1,
                "| Tuesday 3 March 2026, `19:59` | Wednesday 4 March 2026 | allowed |",
                || {
                    ensure!(
                        order::place(
                            "O-1".to_owned(),
                            "CUST-1".to_owned(),
                            "ada@example.com".to_owned(),
                            d("2026-03-04"),
                            addr(),
                            None,
                            &one_line(),
                            &cat(),
                            ts("2026-03-03T19:59:00Z"),
                        )
                        .is_ok(),
                        "Tue 19:59 for Wed 4 Mar allowed"
                    );
                    Ok(())
                },
            );
            r.row(2, "| Tuesday 3 March 2026, `20:00` | Wednesday 4 March 2026 | refused (cut-off reached) |", || {
                ensure!(
                    matches!(
                        order::place(
                            "O-1".to_owned(),
                            "CUST-1".to_owned(),
                            "ada@example.com".to_owned(),
                            d("2026-03-04"),
                            addr(),
        None,
                            &one_line(),
                            &cat(),
                            ts("2026-03-03T20:00:00Z"),
                        ),
                        Err(PlacementRefusal::OrderRequestInvalid(ref vs))
                            if matches!(vs.as_slice(), [PlacementViolation::OrderCutOffReached(_)])
                    ),
                    "Tue 20:00 for Wed 4 Mar refused"
                );
                Ok(())
            });
            r.row(3, "| Tuesday 3 March 2026, `10:00` | Tuesday 3 March 2026 | refused (cut-off passed) |", || {
                ensure!(
                    matches!(
                        order::place(
                            "O-1".to_owned(),
                            "CUST-1".to_owned(),
                            "ada@example.com".to_owned(),
                            d("2026-03-03"),
                            addr(),
        None,
                            &one_line(),
                            &cat(),
                            ts("2026-03-03T10:00:00Z"),
                        ),
                        Err(PlacementRefusal::OrderRequestInvalid(ref vs))
                            if matches!(vs.as_slice(), [PlacementViolation::OrderCutOffReached(_)])
                    ),
                    "Tue 10:00 for Tue 3 Mar refused"
                );
                Ok(())
            });
            r.row(
                4,
                "| Tuesday 3 March 2026, `20:30` | Thursday 5 March 2026 | allowed |",
                || {
                    ensure!(
                        order::place(
                            "O-1".to_owned(),
                            "CUST-1".to_owned(),
                            "ada@example.com".to_owned(),
                            d("2026-03-05"),
                            addr(),
                            None,
                            &one_line(),
                            &cat(),
                            ts("2026-03-03T20:30:00Z"),
                        )
                        .is_ok(),
                        "Tue 20:30 for Thu 5 Mar allowed"
                    );
                    Ok(())
                },
            );
        }),
        // BR-ORD-009: 2 rows
        rule("BR-ORD-009", |r| {
            r.row(
                1,
                "| `2.01` per kg | `2.49` per kg | `2.01` per kg |",
                || {
                    let mut c = cat();
                    let (ord, _) = order::place(
                        "O-1".to_owned(),
                        "CUST-1".to_owned(),
                        "ada@example.com".to_owned(),
                        d("2026-03-04"),
                        addr(),
                        None,
                        &[
                            line("PEAR-CONF", RequestedQuantity::Grams(500)),
                            line("OIL-OLIV-1L", RequestedQuantity::Pieces(2)),
                        ],
                        &c,
                        ts("2026-03-02T10:15:00Z"),
                    )
                    .map_err(|e| format!("{e:?}"))?;
                    let updated = catalogue::set_price(Some(&c["PEAR-CONF"]), 249)
                        .map_err(|e| format!("{e:?}"))?;
                    c.insert("PEAR-CONF".to_owned(), updated);
                    let (conf, _) =
                        order::confirm(&ord, ord.maximum_total_cents, ts("2026-03-02T10:17:00Z"));
                    let (fin, _) = order::finalize_total(
                        &conf,
                        &picked_map(&[
                            ("PEAR-CONF", PickedQuantity::Grams(500)),
                            ("OIL-OLIV-1L", PickedQuantity::Pieces(2)),
                        ]),
                        ts("2026-03-04T07:40:00Z"),
                    );
                    ensure!(
                        fin.lines[0].agreed_price_cents == 201
                            && fin.lines[0].final_amount_cents == Some(101),
                        "price increase to 249c leaves agreed price 201c"
                    );
                    Ok(())
                },
            );
            r.row(
                2,
                "| `2.01` per kg | `1.50` per kg | `2.01` per kg |",
                || {
                    let mut c = cat();
                    let (ord, _) = order::place(
                        "O-1".to_owned(),
                        "CUST-1".to_owned(),
                        "ada@example.com".to_owned(),
                        d("2026-03-04"),
                        addr(),
                        None,
                        &[
                            line("PEAR-CONF", RequestedQuantity::Grams(500)),
                            line("OIL-OLIV-1L", RequestedQuantity::Pieces(2)),
                        ],
                        &c,
                        ts("2026-03-02T10:15:00Z"),
                    )
                    .map_err(|e| format!("{e:?}"))?;
                    let updated = catalogue::set_price(Some(&c["PEAR-CONF"]), 150)
                        .map_err(|e| format!("{e:?}"))?;
                    c.insert("PEAR-CONF".to_owned(), updated);
                    let (conf, _) =
                        order::confirm(&ord, ord.maximum_total_cents, ts("2026-03-02T10:17:00Z"));
                    let (fin, _) = order::finalize_total(
                        &conf,
                        &picked_map(&[
                            ("PEAR-CONF", PickedQuantity::Grams(500)),
                            ("OIL-OLIV-1L", PickedQuantity::Pieces(2)),
                        ]),
                        ts("2026-03-04T07:40:00Z"),
                    );
                    ensure!(
                        fin.lines[0].agreed_price_cents == 201
                            && fin.lines[0].final_amount_cents == Some(101),
                        "price drop to 150c leaves agreed price 201c"
                    );
                    Ok(())
                },
            );
        }),
        // BR-ORD-010: 4 rows
        rule("BR-ORD-010", |r| {
            r.row(
                1,
                "| `2.01` per kg (201 cents) | `500 g` | `100.5` cents |",
                || {
                    ensure!(
                        pricing::exact_picked_millicents(201, PickedQuantity::Grams(500))
                            == 100_500,
                        "201 * 500g = 100.5c (100500 millicents)"
                    );
                    Ok(())
                },
            );
            r.row(
                2,
                "| `2.01` per kg (201 cents) | `540 g` | `108.54` cents |",
                || {
                    ensure!(
                        pricing::exact_picked_millicents(201, PickedQuantity::Grams(540))
                            == 108_540,
                        "201 * 540g = 108.54c (108540 millicents)"
                    );
                    Ok(())
                },
            );
            r.row(
                3,
                "| `2.01` per kg (201 cents) | `0 g` | `0` cents |",
                || {
                    ensure!(
                        pricing::exact_picked_millicents(201, PickedQuantity::Grams(0)) == 0,
                        "201 * 0g = 0c"
                    );
                    Ok(())
                },
            );
            r.row(
                4,
                "| `8.90` per piece (890 cents) | `2 pieces` | `1,780` cents |",
                || {
                    ensure!(
                        pricing::exact_picked_millicents(890, PickedQuantity::Pieces(2))
                            == 1_780_000,
                        "890 * 2pcs = 1780c (1780000 millicents)"
                    );
                    Ok(())
                },
            );
        }),
        // BR-ORD-011: 5 rows
        rule("BR-ORD-011", |r| {
            r.row(1, "| `100.5, 100.5, 1,780` | `1,981` | `19.81` |", || {
                ensure!(
                    pricing::allocate_line_amounts(&[100_500, 100_500, 1_780_000]).0 == 1981,
                    "1981 exact -> 1981c"
                );
                Ok(())
            });
            r.row(
                2,
                "| `110.55, 110.55, 1,780` | `2,001.1` | `20.01` |",
                || {
                    ensure!(
                        pricing::allocate_line_amounts(&[110_550, 110_550, 1_780_000]).0 == 2001,
                        "2001.1 -> 2001c"
                    );
                    Ok(())
                },
            );
            r.row(3, "| `108.54, 0, 1,780` | `1,888.54` | `18.89` |", || {
                ensure!(
                    pricing::allocate_line_amounts(&[108_540, 0, 1_780_000]).0 == 1889,
                    "1888.54 -> 1889c"
                );
                Ok(())
            });
            r.row(4, "| `100.5` | `100.5` | `1.01` |", || {
                ensure!(
                    pricing::round_half_up_cents(100_500) == 101,
                    "100.5 -> 101c half-up"
                );
                Ok(())
            });
            r.row(5, "| `0.001` | `0.001` | `0.00` |", || {
                ensure!(pricing::round_half_up_cents(1) == 0, "0.001 -> 0c");
                Ok(())
            });
        }),
        // BR-ORD-012: 3 rows
        rule("BR-ORD-012", |r| {
            r.row(
                1,
                "| `100.5, 100.5, 1,780` | `19.81` | `1.01, 1.00, 17.80` |",
                || {
                    ensure!(
                        pricing::allocate_line_amounts(&[100_500, 100_500, 1_780_000])
                            == (1981, vec![101, 100, 1780]),
                        "tie break -> (1981, [101, 100, 1780])"
                    );
                    Ok(())
                },
            );
            r.row(
                2,
                "| `108.54, 0, 1,780` | `18.89` | `1.09, 0.00, 17.80` |",
                || {
                    ensure!(
                        pricing::allocate_line_amounts(&[108_540, 0, 1_780_000])
                            == (1889, vec![109, 0, 1780]),
                        "picked allocation -> (1889, [109, 0, 1780])"
                    );
                    Ok(())
                },
            );
            r.row(
                3,
                "| `33.4, 33.4, 33.4` | `1.00` | `0.34, 0.33, 0.33` |",
                || {
                    ensure!(
                        pricing::allocate_line_amounts(&[33_400, 33_400, 33_400])
                            == (100, vec![34, 33, 33]),
                        "3x33.4 -> (100, [34, 33, 33])"
                    );
                    Ok(())
                },
            );
        }),
        // BR-ORD-013: 2 rows
        rule("BR-ORD-013", |r| {
            r.row(1, "| `15.00` | allowed |", || {
                ensure!(
                    order::place(
                        "O-1".to_owned(),
                        "CUST-1".to_owned(),
                        "ada@example.com".to_owned(),
                        d("2026-03-04"),
                        addr(),
                        None,
                        &[line("ITEM-1500", RequestedQuantity::Pieces(1))],
                        &cat(),
                        ts("2026-03-02T10:15:00Z"),
                    )
                    .is_ok(),
                    "1500c allowed"
                );
                Ok(())
            });
            r.row(2, "| `14.99` | refused |", || {
                ensure!(
                    order::place(
                        "O-1".to_owned(),
                        "CUST-1".to_owned(),
                        "ada@example.com".to_owned(),
                        d("2026-03-04"),
                        addr(),
                        None,
                        &[line("ITEM-1499", RequestedQuantity::Pieces(1))],
                        &cat(),
                        ts("2026-03-02T10:15:00Z"),
                    ) == Err(PlacementRefusal::BelowMinimumOrderValue {
                        estimated_merchandise_total_cents: 1499,
                        minimum_cents: 1500,
                    }),
                    "1499c refused"
                );
                Ok(())
            });
        }),
        // BR-ORD-014: 3 rows
        rule("BR-ORD-014", |r| {
            r.row(1, "| `19.81` | `4.90` |", || {
                ensure!(pricing::delivery_fee_cents(1981) == 490, "1981 -> 490");
                Ok(())
            });
            r.row(2, "| `39.99` | `4.90` |", || {
                ensure!(pricing::delivery_fee_cents(3999) == 490, "3999 -> 490");
                Ok(())
            });
            r.row(3, "| `40.00` | `0.00` |", || {
                ensure!(pricing::delivery_fee_cents(4000) == 0, "4000 -> 0");
                Ok(())
            });
        }),
        // BR-ORD-015: 3 rows
        rule("BR-ORD-015", |r| {
            r.row(1, "| Two `500 g` lines at `2.01`/kg (upper weight limit `550 g` each = `110.55` cents each) + `2` pieces at `8.90` (`1,780` cents); delivery fee `4.90` | `20.01` (`2,001.1` cents rounded) | `24.91` |", || {
                let ord = place_worked_order();
                ensure!(
                    ord.maximum_merchandise_total_cents == 2001 && ord.maximum_total_cents == 2491,
                    "worked example max merch 2001, max total 2491"
                );
                Ok(())
            });
            r.row(2, "| One `10,000 g` line at `2.00`/kg (upper weight limit `11,000 g` = `2,200` cents); delivery fee `4.90` (estimated `20.00 < 40.00`) | `22.00` | `26.90` |", || {
                let (ord, _) = order::place(
                    "O-2".to_owned(),
                    "CUST-1".to_owned(),
                    "ada@example.com".to_owned(),
                    d("2026-03-04"),
                    addr(),
        None,
                    &[line("BULK-200", RequestedQuantity::Grams(10_000))],
                    &cat(),
                    ts("2026-03-02T10:15:00Z"),
                )
                .map_err(|e| format!("{e:?}"))?;
                ensure!(
                    ord.delivery_fee_cents == 490
                        && ord.maximum_merchandise_total_cents == 2200
                        && ord.maximum_total_cents == 2690,
                    "10kg@2.00 -> max merch 2200, fee 490, max total 2690"
                );
                Ok(())
            });
            r.row(3, "| One `50 g` line at `0.01`/kg (upper weight limit `55 g` = `0.055` cents) + `1` piece at `40.00` (`4,000` cents); delivery fee `0.00` (estimated `40.00 >= 40.00`) | `40.00` (`4,000.055` cents rounded) | `40.00` |", || {
                let (ord, _) = order::place(
                    "O-3".to_owned(),
                    "CUST-1".to_owned(),
                    "ada@example.com".to_owned(),
                    d("2026-03-04"),
                    addr(),
        None,
                    &[
                        line("PENNY-W", RequestedQuantity::Grams(50)),
                        line("ITEM-4000", RequestedQuantity::Pieces(1)),
                    ],
                    &cat(),
                    ts("2026-03-02T10:15:00Z"),
                )
                .map_err(|e| format!("{e:?}"))?;
                ensure!(
                    ord.delivery_fee_cents == 0
                        && ord.maximum_merchandise_total_cents == 4000
                        && ord.maximum_total_cents == 4000,
                    "50g@0.01 + 40.00 -> max merch 4000, fee 0, max total 4000"
                );
                Ok(())
            });
        }),
        // BR-ORD-016: 2 rows
        rule("BR-ORD-016", |r| {
            r.row(1, "| `540 g` and `0 g` at `2.01`/kg + `2` pieces at `8.90`; delivery fee `4.90` | `18.89` (`1,888.54` cents rounded) | `23.79` |", || {
                let ord = place_worked_order();
                let (conf, _) = order::confirm(&ord, 2491, ts("2026-03-02T10:17:00Z"));
                let (fin, _) = order::finalize_total(
                    &conf,
                    &picked_map(&[
                        ("PEAR-CONF", PickedQuantity::Grams(540)),
                        ("APPL-GALA", PickedQuantity::Grams(0)),
                        ("OIL-OLIV-1L", PickedQuantity::Pieces(2)),
                    ]),
                    ts("2026-03-04T07:40:00Z"),
                );
                ensure!(
                    matches!(
                        fin.stage,
                        OrderStage::Finalized {
                            final_merchandise_total_cents: 1889,
                            final_total_cents: 2379,
                            ..
                        }
                    ),
                    "worked example final merch 1889, final total 2379"
                );
                Ok(())
            });
            r.row(2, "| `1 g` at `0.01`/kg + `0` pieces at `40.00`; delivery fee `0.00` | `0.00` (`0.001` cents rounded) | `0.00` |", || {
                let (ord, _) = order::place(
                    "O-Z".to_owned(),
                    "CUST-1".to_owned(),
                    "ada@example.com".to_owned(),
                    d("2026-03-04"),
                    addr(),
        None,
                    &[
                        line("PENNY-W", RequestedQuantity::Grams(50)),
                        line("ITEM-4000", RequestedQuantity::Pieces(1)),
                    ],
                    &cat(),
                    ts("2026-03-02T10:15:00Z"),
                )
                .map_err(|e| format!("{e:?}"))?;
                let (conf, _) = order::confirm(&ord, 4000, ts("2026-03-02T10:17:00Z"));
                let (fin, _) = order::finalize_total(
                    &conf,
                    &picked_map(&[
                        ("PENNY-W", PickedQuantity::Grams(1)),
                        ("ITEM-4000", PickedQuantity::Pieces(0)),
                    ]),
                    ts("2026-03-04T07:40:00Z"),
                );
                ensure!(
                    matches!(
                        fin.stage,
                        OrderStage::Finalized {
                            final_merchandise_total_cents: 0,
                            final_total_cents: 0,
                            ..
                        }
                    ),
                    "1g@0.01 + 0pcs@40.00 -> final merch 0, final total 0"
                );
                Ok(())
            });
        }),
        // BR-ORD-017: 2 rows
        rule("BR-ORD-017", |r| {
            r.row(
                1,
                "| `awaiting payment` | `confirmed` | `Order Confirmed` |",
                || {
                    let ord = place_worked_order();
                    let (conf, evts) = order::confirm(&ord, 2491, ts("2026-03-02T10:17:00Z"));
                    ensure!(
                        matches!(conf.stage, OrderStage::Confirmed { .. })
                            && matches!(evts.as_slice(), [OrderingEvent::OrderConfirmed { .. }]),
                        "awaiting payment -> Confirmed + OrderConfirmed"
                    );
                    Ok(())
                },
            );
            r.row(2, "| `cancelled` | `cancelled` | — |", || {
                let ord = place_worked_order();
                let (can, _, _) = order::cancel(Some(&ord), "CUST-1", ts("2026-03-02T10:16:00Z"))
                    .map_err(|e| format!("{e:?}"))?;
                let (still_can, evts) = order::confirm(&can, 2491, ts("2026-03-02T10:17:00Z"));
                ensure!(
                    matches!(still_can.stage, OrderStage::Cancelled { .. }) && evts.is_empty(),
                    "cancelled + PaymentAuthorized stays Cancelled with no event"
                );
                Ok(())
            });
        }),
        // BR-ORD-018: 3 rows
        rule("BR-ORD-018", |r| {
            r.row(1, "| `confirmed`, cut-off Tuesday `20:00` | Tuesday `19:59` | cancelled (`customer request`) |", || {
                let ord = place_worked_order();
                let (conf, _) = order::confirm(&ord, 2491, ts("2026-03-02T10:17:00Z"));
                let (can, _, evt) =
                    order::cancel(Some(&conf), "CUST-1", ts("2026-03-03T19:59:00Z"))
                        .map_err(|e| format!("{e:?}"))?;
                ensure!(
                    matches!(
                        can.stage,
                        OrderStage::Cancelled {
                            reason: CancellationReason::CustomerRequest,
                            ..
                        }
                    ) && evt.is_some(),
                    "confirmed at Tue 19:59 -> cancelled(customer-request)"
                );
                Ok(())
            });
            r.row(
                2,
                "| `confirmed`, cut-off Tuesday `20:00` | Tuesday `20:00` | refused |",
                || {
                    let ord = place_worked_order();
                    let (conf, _) = order::confirm(&ord, 2491, ts("2026-03-02T10:17:00Z"));
                    ensure!(
                        matches!(
                            order::cancel(Some(&conf), "CUST-1", ts("2026-03-03T20:00:00Z")),
                            Err(CancelRefusal::OrderCutOffReached(_))
                        ),
                        "confirmed at Tue 20:00 refused"
                    );
                    Ok(())
                },
            );
            r.row(3, "| `awaiting payment`, cut-off Tuesday `20:00` | Monday `09:00` | cancelled (`customer request`) |", || {
                let ord = place_worked_order();
                let (can, _, _) = order::cancel(Some(&ord), "CUST-1", ts("2026-03-02T09:00:00Z"))
                    .map_err(|e| format!("{e:?}"))?;
                ensure!(
                    matches!(
                        can.stage,
                        OrderStage::Cancelled {
                            reason: CancellationReason::CustomerRequest,
                            ..
                        }
                    ),
                    "awaiting payment at Mon 09:00 -> cancelled(customer-request)"
                );
                Ok(())
            });
        }),
        // BR-ORD-019: 3 rows
        rule("BR-ORD-019", |r| {
            r.row(
                1,
                "| `awaiting payment` | `Payment Lapsed` | `cancelled` (`payment lapsed`) |",
                || {
                    let ord = place_worked_order();
                    let (lapsed, evts) = order::cancel_lapsed(&ord, ts("2026-03-03T20:00:00Z"));
                    ensure!(
                        matches!(
                            lapsed.stage,
                            OrderStage::Cancelled {
                                reason: CancellationReason::PaymentLapsed,
                                ..
                            }
                        ) && !evts.is_empty(),
                        "awaiting payment + PaymentLapsed -> cancelled(payment-lapsed)"
                    );
                    Ok(())
                },
            );
            r.row(2, "| `confirmed` | `Shipment Unfulfillable` | `cancelled` (`shipment unfulfillable`) |", || {
                let ord = place_worked_order();
                let (conf, _) = order::confirm(&ord, 2491, ts("2026-03-02T10:17:00Z"));
                let (unf, evts) = order::cancel_unfulfillable(&conf, ts("2026-03-04T07:40:00Z"));
                ensure!(
                    matches!(
                        unf.stage,
                        OrderStage::Cancelled {
                            reason: CancellationReason::ShipmentUnfulfillable,
                            ..
                        }
                    ) && !evts.is_empty(),
                    "confirmed + ShipmentUnfulfillable -> cancelled(shipment-unfulfillable)"
                );
                Ok(())
            });
            r.row(3, "| `cancelled` (`customer request`) | `Payment Lapsed` | `cancelled` (`customer request`, preserved) |", || {
                let ord = place_worked_order();
                let (can, _, _) = order::cancel(Some(&ord), "CUST-1", ts("2026-03-03T19:00:00Z"))
                    .map_err(|e| format!("{e:?}"))?;
                let (still, evts) = order::cancel_lapsed(&can, ts("2026-03-03T20:00:00Z"));
                ensure!(
                    matches!(
                        still.stage,
                        OrderStage::Cancelled {
                            reason: CancellationReason::CustomerRequest,
                            ..
                        }
                    ) && evts.is_empty(),
                    "cancelled(customer-request) preserved on PaymentLapsed"
                );
                Ok(())
            });
        }),
        // BR-ORD-020: 4 rows
        rule("BR-ORD-020", |r| {
            let make_dispatched_2379 = || {
                let ord = place_worked_order();
                let (conf, _) = order::confirm(&ord, 2491, ts("2026-03-02T10:17:00Z"));
                let (fin, _) = order::finalize_total(
                    &conf,
                    &picked_map(&[
                        ("PEAR-CONF", PickedQuantity::Grams(540)),
                        ("APPL-GALA", PickedQuantity::Grams(0)),
                        ("OIL-OLIV-1L", PickedQuantity::Pieces(2)),
                    ]),
                    ts("2026-03-04T07:40:00Z"),
                );
                order::record_dispatch(
                    &fin,
                    "C-1".to_owned(),
                    "TRACK-22".to_owned(),
                    ts("2026-03-04T08:30:00Z"),
                    ts("2026-03-04T08:30:00Z"),
                )
            };
            r.row(1, "| `parcel lost` | `23.79` | Delivery refund `23.79` (`Order Undelivered`, `Refund Granted`) |", || {
                let disp = make_dispatched_2379();
                let (undel, evts) = order::record_delivery_failure(
                    &disp,
                    FailureReason::ParcelLost,
                    || "REF-1".to_owned(),
                    ts("2026-03-04T11:20:00Z"),
                );
                ensure!(
                    matches!(undel.stage, OrderStage::Undelivered { .. })
                        && evts.len() == 2
                        && matches!(evts[0], OrderingEvent::OrderUndelivered { .. })
                        && matches!(
                            &evts[1],
                            OrderingEvent::RefundGranted { refund, .. } if refund.amount_cents == 2379
                        ),
                    "parcel-lost with 2379 -> OrderUndelivered + RefundGranted(2379)"
                );
                Ok(())
            });
            r.row(2, "| `parcel damaged` | `23.79` | Delivery refund `23.79` (`Order Undelivered`, `Refund Granted`) |", || {
                let disp = make_dispatched_2379();
                let (undel, evts) = order::record_delivery_failure(
                    &disp,
                    FailureReason::ParcelDamaged,
                    || "REF-1".to_owned(),
                    ts("2026-03-04T11:20:00Z"),
                );
                ensure!(
                    matches!(undel.stage, OrderStage::Undelivered { .. })
                        && evts.len() == 2
                        && matches!(
                            &evts[1],
                            OrderingEvent::RefundGranted { refund, .. } if refund.amount_cents == 2379
                        ),
                    "parcel-damaged with 2379 -> OrderUndelivered + RefundGranted(2379)"
                );
                Ok(())
            });
            r.row(
                3,
                "| `parcel lost` | `0.00` | `0.00` (exclusively `Order Undelivered`) |",
                || {
                    let (ord, _) = order::place(
                        "O-Z".to_owned(),
                        "CUST-1".to_owned(),
                        "ada@example.com".to_owned(),
                        d("2026-03-04"),
                        addr(),
                        None,
                        &[
                            line("PENNY-W", RequestedQuantity::Grams(50)),
                            line("ITEM-4000", RequestedQuantity::Pieces(1)),
                        ],
                        &cat(),
                        ts("2026-03-02T10:15:00Z"),
                    )
                    .map_err(|e| format!("{e:?}"))?;
                    let (conf, _) = order::confirm(&ord, 4000, ts("2026-03-02T10:17:00Z"));
                    let (fin, _) = order::finalize_total(
                        &conf,
                        &picked_map(&[
                            ("PENNY-W", PickedQuantity::Grams(1)),
                            ("ITEM-4000", PickedQuantity::Pieces(0)),
                        ]),
                        ts("2026-03-04T07:40:00Z"),
                    );
                    let disp = order::record_dispatch(
                        &fin,
                        "C-1".to_owned(),
                        "TRACK-Z".to_owned(),
                        ts("2026-03-04T08:30:00Z"),
                        ts("2026-03-04T08:30:00Z"),
                    );
                    let (undel, evts) = order::record_delivery_failure(
                        &disp,
                        FailureReason::ParcelLost,
                        || "REF-1".to_owned(),
                        ts("2026-03-04T11:20:00Z"),
                    );
                    ensure!(
                        matches!(undel.stage, OrderStage::Undelivered { .. })
                            && matches!(evts.as_slice(), [OrderingEvent::OrderUndelivered { .. }]),
                        "parcel-lost with 0 final total -> only OrderUndelivered"
                    );
                    Ok(())
                },
            );
            r.row(
                4,
                "| `recipient absent` | `23.79` | `0.00` (exclusively `Order Undelivered`) |",
                || {
                    let disp = make_dispatched_2379();
                    let (undel, evts) = order::record_delivery_failure(
                        &disp,
                        FailureReason::RecipientAbsent,
                        || "REF-1".to_owned(),
                        ts("2026-03-04T11:20:00Z"),
                    );
                    ensure!(
                        matches!(undel.stage, OrderStage::Undelivered { .. })
                            && matches!(evts.as_slice(), [OrderingEvent::OrderUndelivered { .. }]),
                        "recipient-absent with 2379 -> only OrderUndelivered"
                    );
                    Ok(())
                },
            );
        }),
        // BR-ORD-021: 6 rows
        rule("BR-ORD-021", |r| {
            r.row(1, "| Line 1 (`REQ-300`), Wednesday `11:25` while order still stands in `dispatched` | refused (stage requires `delivered`; line 1 stays eligible) |", || {
                let disp = dispatched_four_line_order();
                ensure!(
                    order::request_line_refund(
                        Some(&disp),
                        "CUST-1",
                        "PEAR-CONF",
                        "poor-quality",
                        "REF-1".to_owned(),
                        ts("2026-03-04T11:25:00Z"),
                    ) == Err(LineRefundRefusal::OrderNotDelivered("dispatched")),
                    "line refund while dispatched refused"
                );
                Ok(())
            });
            r.row(2, "| Line 1 (`REQ-301`), Thursday `09:00` (order in `delivered`) | granted (`1.09`) |", || {
                let del = delivered_four_line_order();
                let (_, rec, _) = order::request_line_refund(
                    Some(&del),
                    "CUST-1",
                    "PEAR-CONF",
                    "poor-quality",
                    "REF-1".to_owned(),
                    ts("2026-03-05T09:00:00Z"),
                )
                .map_err(|e| format!("{e:?}"))?;
                ensure!(rec.amount_cents == 109, "line 1 granted 109c");
                Ok(())
            });
            r.row(3, "| Line 1 (`REQ-302`, fresh request identifier), Thursday `10:00` | refused (line already refunded) |", || {
                let del = delivered_four_line_order();
                let (after1, _, _) = order::request_line_refund(
                    Some(&del),
                    "CUST-1",
                    "PEAR-CONF",
                    "poor-quality",
                    "REF-1".to_owned(),
                    ts("2026-03-05T09:00:00Z"),
                )
                .map_err(|e| format!("{e:?}"))?;
                ensure!(
                    order::request_line_refund(
                        Some(&after1),
                        "CUST-1",
                        "PEAR-CONF",
                        "poor-quality",
                        "REF-2".to_owned(),
                        ts("2026-03-05T10:00:00Z"),
                    ) == Err(LineRefundRefusal::LineAlreadyRefunded),
                    "second refund on line 1 refused"
                );
                Ok(())
            });
            r.row(4, "| Line 2 (`REQ-303`), Thursday `09:00` | refused (final line amount equals `0.00`) |", || {
                let del = delivered_four_line_order();
                ensure!(
                    order::request_line_refund(
                        Some(&del),
                        "CUST-1",
                        "APPL-GALA",
                        "poor-quality",
                        "REF-3".to_owned(),
                        ts("2026-03-05T09:00:00Z"),
                    ) == Err(LineRefundRefusal::NothingCharged),
                    "zero-amount line 2 refused"
                );
                Ok(())
            });
            r.row(5, "| Line 3 (`REQ-304`), Friday `11:20` | granted (`17.80`; exact 48-hour boundary) |", || {
                let del = delivered_four_line_order();
                let (_, rec, _) = order::request_line_refund(
                    Some(&del),
                    "CUST-1",
                    "OIL-OLIV-1L",
                    "damaged",
                    "REF-4".to_owned(),
                    ts("2026-03-06T11:20:00Z"),
                )
                .map_err(|e| format!("{e:?}"))?;
                ensure!(
                    rec.amount_cents == 1780,
                    "line 3 at exact 48h boundary granted 1780c"
                );
                Ok(())
            });
            r.row(6, "| Line 4 (`REQ-305`, eligible line with `4.50` final line amount), Friday `11:21` | refused (48-hour window elapsed) |", || {
                let del = delivered_four_line_order();
                ensure!(
                    matches!(
                        order::request_line_refund(
                            Some(&del),
                            "CUST-1",
                            "TRUF-GOLD",
                            "poor-quality",
                            "REF-5".to_owned(),
                            ts("2026-03-06T11:21:00Z"),
                        ),
                        Err(LineRefundRefusal::OutsideRefundWindow { .. })
                    ),
                    "line 4 at 48h+1min refused"
                );
                Ok(())
            });
        }),
        // BR-ORD-022: 5 rows
        rule("BR-ORD-022", |r| {
            r.row(
                1,
                r#"| `"Ada Lovelace"`, `"12 High St"`, `"London"`, `"SW1A 1AA"` | allowed |"#,
                || {
                    ensure!(
                        types::blank_address_fields(&addr()).is_empty(),
                        "complete address allowed"
                    );
                    Ok(())
                },
            );
            r.row(2, r#"| `""` or `"   "` in any field | refused (field requires at least one visible character) |"#, || {
                let bad_addrs = [
                    DeliveryAddress {
                        recipient_name: "   ".to_owned(),
                        ..addr()
                    },
                    DeliveryAddress {
                        street_and_number: "".to_owned(),
                        ..addr()
                    },
                    DeliveryAddress {
                        city: " \t ".to_owned(),
                        ..addr()
                    },
                    DeliveryAddress {
                        postcode: "".to_owned(),
                        ..addr()
                    },
                ];
                for bad in bad_addrs {
                    ensure!(
                        !types::blank_address_fields(&bad).is_empty(),
                        "blank address field must be refused"
                    );
                }
                Ok(())
            });
            r.row(3, r#"| `"\u{00A0}\u{3000}"` (only Unicode `White_Space`) in any field | refused (field requires at least one visible character) |"#, || {
                ensure!(
                    types::blank_address_fields(&address_filled_with("\u{00A0}\u{3000}")).len() == 4,
                    "White_Space-only address fields must be refused"
                );
                Ok(())
            });
            r.row(4, r#"| `"\u{0007}"` (only a control character) in any field | refused (field requires at least one visible character) |"#, || {
                ensure!(
                    types::blank_address_fields(&address_filled_with("\u{0007}")).len() == 4,
                    "control-only address fields must be refused"
                );
                Ok(())
            });
            r.row(5, r#"| `"\u{00A0}London"` (Unicode `White_Space` beside visible characters) in any field | allowed |"#, || {
                ensure!(
                    types::blank_address_fields(&address_filled_with("\u{00A0}London")).is_empty(),
                    "White_Space beside visible characters allowed"
                );
                Ok(())
            });
        }),
        // BR-ORD-023: 5 rows
        rule("BR-ORD-023", |r| {
            r.row(
                1,
                r#"| `"PEAR-CONF"` | `"Conference pears"` | allowed |"#,
                || {
                    ensure!(
                        catalogue::add_product(
                            None,
                            "PEAR-CONF",
                            "Conference pears",
                            "weighed",
                            201
                        )
                        .is_ok(),
                        "non-blank code & name allowed"
                    );
                    Ok(())
                },
            );
            r.row(2, r#"| `""` or `"   "` | `"Conference pears"` | refused (product code requires at least one visible character) |"#, || {
                for blank in ["", "   "] {
                    ensure!(
                        catalogue::add_product(None, blank, "Conference pears", "weighed", 201)
                            == Err(CatalogueRefusal::ProductCodeBlank),
                        "blank product code refused"
                    );
                }
                Ok(())
            });
            r.row(3, r#"| `"PLUM-RED"` | `"   "` | refused (product name requires at least one visible character) |"#, || {
                ensure!(
                    catalogue::add_product(None, "PLUM-RED", "   ", "weighed", 201)
                        == Err(CatalogueRefusal::ProductNameBlank),
                    "blank product name refused"
                );
                Ok(())
            });
            r.row(4, r#"| `"\u{00A0}"` (only Unicode `White_Space`) or `"\u{0007}"` (only a control character) | `"Conference pears"` | refused (product code requires at least one visible character) |"#, || {
                for invisible in ["\u{00A0}", "\u{0007}"] {
                    ensure!(
                        catalogue::add_product(None, invisible, "Conference pears", "weighed", 201)
                            == Err(CatalogueRefusal::ProductCodeBlank),
                        "invisible product code refused"
                    );
                }
                Ok(())
            });
            r.row(5, r#"| `"PLUM-RED"` | `"\u{00A0}"` (only Unicode `White_Space`) or `"\u{0007}"` (only a control character) | refused (product name requires at least one visible character) |"#, || {
                for invisible in ["\u{00A0}", "\u{0007}"] {
                    ensure!(
                        catalogue::add_product(None, "PLUM-RED", invisible, "weighed", 201)
                            == Err(CatalogueRefusal::ProductNameBlank),
                        "invisible product name refused"
                    );
                }
                Ok(())
            });
        }),
        // BR-ORD-024: 4 rows
        rule("BR-ORD-024", |r| {
            r.row(
                1,
                "| Initial | Add `PEAR-CONF` as `weighed product` | allowed |",
                || {
                    let p = catalogue::add_product(None, "PEAR-CONF", "Pears", "weighed", 201)
                        .map_err(|e| format!("{e:?}"))?;
                    ensure!(p.selling_method == SellingMethod::Weighed, "weighed ok");
                    Ok(())
                },
            );
            r.row(2, r#"| Initial | Add `PEAR-CONF` with selling method `"by box"` | refused (selling method must be `weighed product` or `unit product`) |"#, || {
                ensure!(
                    catalogue::add_product(None, "PEAR-CONF", "Pears", "by box", 201)
                        == Err(CatalogueRefusal::SellingMethodUnknown),
                    "by box refused"
                );
                Ok(())
            });
            r.row(3, "| `PEAR-CONF` (`weighed product`) | Withdraw `PEAR-CONF` and add `PEAR-BAG` (`unit product`) | allowed |", || {
                let p = catalogue::add_product(None, "PEAR-CONF", "Pears", "weighed", 201)
                    .map_err(|e| format!("{e:?}"))?;
                let w = catalogue::change_offer_status(Some(&p), "withdrawn")
                    .map_err(|e| format!("{e:?}"))?;
                let bag = catalogue::add_product(None, "PEAR-BAG", "Pear bag", "unit", 350)
                    .map_err(|e| format!("{e:?}"))?;
                ensure!(
                    w.offer_status == OfferStatus::Withdrawn
                        && bag.selling_method == SellingMethod::Unit,
                    "withdraw PEAR-CONF + add PEAR-BAG(unit) allowed"
                );
                Ok(())
            });
            r.row(4, "| `PEAR-CONF` (`weighed product`) | Alter selling method of `PEAR-CONF` to `unit product` | refused (catalogue updates preserve selling method) |", || {
                let p = catalogue::add_product(None, "PEAR-CONF", "Pears", "weighed", 201)
                    .map_err(|e| format!("{e:?}"))?;
                let p2 = catalogue::set_price(Some(&p), 250).map_err(|e| format!("{e:?}"))?;
                let p3 = catalogue::change_offer_status(Some(&p2), "withdrawn")
                    .map_err(|e| format!("{e:?}"))?;
                let dup = catalogue::add_product(Some(&p3), "PEAR-CONF", "Pears", "unit", 250);
                ensure!(
                    p2.selling_method == SellingMethod::Weighed
                        && p3.selling_method == SellingMethod::Weighed
                        && dup == Err(CatalogueRefusal::ProductCodeTaken),
                    "catalogue updates preserve selling method and re-add under same code is refused"
                );
                Ok(())
            });
        }),
        // BR-ORD-025: 4 rows
        rule("BR-ORD-025", |r| {
            r.row(1, "| `PEAR-CONF` available (distinct from all registered codes) | Add `PEAR-CONF` ([UC-011](../use-cases/uc-011-add-a-product.md)) | allowed |", || {
                ensure!(
                    catalogue::add_product(None, "PEAR-CONF", "Pears", "weighed", 201).is_ok(),
                    "available code allowed"
                );
                Ok(())
            });
            r.row(2, "| `PEAR-CONF` registered | Add `PEAR-CONF` ([UC-011](../use-cases/uc-011-add-a-product.md)) | refused (duplicate product code) |", || {
                let existing = &cat()["PEAR-CONF"];
                ensure!(
                    catalogue::add_product(Some(existing), "PEAR-CONF", "Pears", "weighed", 201)
                        == Err(CatalogueRefusal::ProductCodeTaken),
                    "duplicate code refused"
                );
                Ok(())
            });
            r.row(3, "| `PEAR-CONF` registered | Set price or offer status of `PEAR-CONF` ([UC-012](../use-cases/uc-012-set-a-product-price.md), [UC-013](../use-cases/uc-013-change-product-offer-status.md)) | allowed |", || {
                let existing = &cat()["PEAR-CONF"];
                ensure!(
                    catalogue::set_price(Some(existing), 250).is_ok()
                        && catalogue::change_offer_status(Some(existing), "withdrawn").is_ok(),
                    "registered product allows set_price and change_offer_status"
                );
                Ok(())
            });
            r.row(4, "| `FIG-FRESH` (distinct from every registered product code) | Set price or offer status of `FIG-FRESH` ([UC-012](../use-cases/uc-012-set-a-product-price.md), [UC-013](../use-cases/uc-013-change-product-offer-status.md)) | refused (product code differs from all registered catalogue codes) |", || {
                ensure!(
                    catalogue::set_price(None, 250) == Err(CatalogueRefusal::ProductNotFound)
                        && catalogue::change_offer_status(None, "withdrawn")
                            == Err(CatalogueRefusal::ProductNotFound),
                    "unregistered code FIG-FRESH refused on set_price and change_offer_status"
                );
                Ok(())
            });
        }),
        // BR-ORD-026: 4 rows
        rule("BR-ORD-026", |r| {
            r.row(
                1,
                "| `weighed product` (`PEAR-CONF`) | `500 g` | allowed |",
                || {
                    ensure!(
                        order::place(
                            "O-1".to_owned(),
                            "CUST-1".to_owned(),
                            "ada@example.com".to_owned(),
                            d("2026-03-04"),
                            addr(),
                            None,
                            &[
                                line("PEAR-CONF", RequestedQuantity::Grams(500)),
                                line("OIL-OLIV-1L", RequestedQuantity::Pieces(2)),
                            ],
                            &cat(),
                            ts("2026-03-02T10:15:00Z"),
                        )
                        .is_ok(),
                        "weighed PEAR-CONF with 500g allowed"
                    );
                    Ok(())
                },
            );
            r.row(2, "| `weighed product` (`PEAR-CONF`) | `3 pieces` | refused (weighed product requires weight in grams) |", || {
                ensure!(
                    order::place(
                        "O-1".to_owned(),
                        "CUST-1".to_owned(),
                        "ada@example.com".to_owned(),
                        d("2026-03-04"),
                        addr(),
        None,
                        &[
                            line("PEAR-CONF", RequestedQuantity::Pieces(3)),
                            line("OIL-OLIV-1L", RequestedQuantity::Pieces(2)),
                        ],
                        &cat(),
                        ts("2026-03-02T10:15:00Z"),
                    ) == Err(PlacementRefusal::OrderRequestInvalid(vec![
                        PlacementViolation::MeasureMismatch {
                            product_code: "PEAR-CONF".to_owned(),
                            selling_method: SellingMethod::Weighed,
                        }
                    ])),
                    "weighed PEAR-CONF with 3 pieces refused"
                );
                Ok(())
            });
            r.row(
                3,
                "| `unit product` (`OIL-OLIV-1L`) | `2 pieces` | allowed |",
                || {
                    ensure!(
                        order::place(
                            "O-1".to_owned(),
                            "CUST-1".to_owned(),
                            "ada@example.com".to_owned(),
                            d("2026-03-04"),
                            addr(),
                            None,
                            &[line("OIL-OLIV-1L", RequestedQuantity::Pieces(2))],
                            &cat(),
                            ts("2026-03-02T10:15:00Z"),
                        )
                        .is_ok(),
                        "unit OIL-OLIV-1L with 2 pieces allowed"
                    );
                    Ok(())
                },
            );
            r.row(4, "| `unit product` (`OIL-OLIV-1L`) | `500 g` | refused (unit product requires piece count) |", || {
                ensure!(
                    order::place(
                        "O-1".to_owned(),
                        "CUST-1".to_owned(),
                        "ada@example.com".to_owned(),
                        d("2026-03-04"),
                        addr(),
        None,
                        &[line("OIL-OLIV-1L", RequestedQuantity::Grams(500))],
                        &cat(),
                        ts("2026-03-02T10:15:00Z"),
                    ) == Err(PlacementRefusal::OrderRequestInvalid(vec![
                        PlacementViolation::MeasureMismatch {
                            product_code: "OIL-OLIV-1L".to_owned(),
                            selling_method: SellingMethod::Unit,
                        }
                    ])),
                    "unit OIL-OLIV-1L with 500g refused"
                );
                Ok(())
            });
        }),
        // BR-ORD-027: 12 rows
        rule("BR-ORD-027", |r| {
            let place_with_note = |note: Option<String>| {
                order::place(
                    "O-1".to_owned(),
                    "CUST-1".to_owned(),
                    "ada@example.com".to_owned(),
                    d("2026-03-04"),
                    addr(),
                    note,
                    &[line("OIL-OLIV-1L", RequestedQuantity::Pieces(2))],
                    &cat(),
                    ts("2026-03-02T10:15:00Z"),
                )
            };
            r.row(1, "| omitted (no delivery note) | allowed |", || {
                let res = place_with_note(None);
                ensure!(
                    matches!(res, Ok((ref o, _)) if o.delivery_note.is_none()),
                    "omitted delivery note allowed"
                );
                Ok(())
            });
            r.row(
                2,
                "| `\"Leave by the back gate\"` (`22` code points) | allowed |",
                || {
                    let note = "Leave by the back gate";
                    ensure!(
                        order::is_valid_delivery_note(note)
                            && matches!(
                                place_with_note(Some(note.to_owned())),
                                Ok((ref o, _)) if o.delivery_note.as_deref() == Some(note)
                            ),
                        "22-code-point delivery note allowed"
                    );
                    Ok(())
                },
            );
            r.row(3, "| `\"A\"` (`1` code point) | allowed |", || {
                ensure!(
                    order::is_valid_delivery_note("A")
                        && place_with_note(Some("A".to_owned())).is_ok(),
                    "1-code-point delivery note allowed"
                );
                Ok(())
            });
            r.row(
                4,
                "| `198` ASCII `'a'` + `\"e\\u{0301}\"` (`200` Unicode code points, `199` graphemes) | allowed |",
                || {
                    let note = format!("{}e\u{0301}", "a".repeat(198));
                    ensure!(
                        note.chars().count() == 200
                            && order::is_valid_delivery_note(&note)
                            && place_with_note(Some(note)).is_ok(),
                        "200 Unicode code points allowed"
                    );
                    Ok(())
                },
            );
            r.row(
                5,
                "| `199` ASCII `'a'` + `\"e\\u{0301}\"` (`201` Unicode code points, `200` graphemes) | refused (length exceeds `200` code points) |",
                || {
                    let note = format!("{}e\u{0301}", "a".repeat(199));
                    ensure!(
                        note.chars().count() == 201
                            && !order::is_valid_delivery_note(&note)
                            && place_with_note(Some(note))
                                == Err(PlacementRefusal::OrderRequestInvalid(vec![
                                    PlacementViolation::DeliveryNoteInvalid
                                ])),
                        "201 Unicode code points refused"
                    );
                    Ok(())
                },
            );
            r.row(
                6,
                "| `\"\"` (`0` code points) | refused (length below `1` code point) |",
                || {
                    ensure!(
                        !order::is_valid_delivery_note("")
                            && place_with_note(Some(String::new()))
                                == Err(PlacementRefusal::OrderRequestInvalid(vec![
                                    PlacementViolation::DeliveryNoteInvalid
                                ])),
                        "empty delivery note refused"
                    );
                    Ok(())
                },
            );
            r.row(
                7,
                "| `\" Leave by the back gate\"` (leading `U+0020`) | refused (leading `U+0020` space) |",
                || {
                    ensure!(
                        !order::is_valid_delivery_note(" Leave by the back gate")
                            && place_with_note(Some(" Leave by the back gate".to_owned()))
                                == Err(PlacementRefusal::OrderRequestInvalid(vec![
                                    PlacementViolation::DeliveryNoteInvalid
                                ])),
                        "leading U+0020 space refused"
                    );
                    Ok(())
                },
            );
            r.row(
                8,
                "| `\"Leave by the back gate \"` (trailing `U+0020`) | refused (trailing `U+0020` space) |",
                || {
                    ensure!(
                        !order::is_valid_delivery_note("Leave by the back gate ")
                            && place_with_note(Some("Leave by the back gate ".to_owned()))
                                == Err(PlacementRefusal::OrderRequestInvalid(vec![
                                    PlacementViolation::DeliveryNoteInvalid
                                ])),
                        "trailing U+0020 space refused"
                    );
                    Ok(())
                },
            );
            r.row(
                9,
                "| `\"\\u{00A0}Ring bell\\u{00A0}\"` (leading and trailing `U+00A0`, neither `U+0020` nor control) | allowed |",
                || {
                    let note = "\u{00A0}Ring bell\u{00A0}";
                    ensure!(
                        order::is_valid_delivery_note(note)
                            && matches!(
                                place_with_note(Some(note.to_owned())),
                                Ok((ref o, _)) if o.delivery_note.as_deref() == Some(note)
                            ),
                        "leading and trailing U+00A0 allowed without trim"
                    );
                    Ok(())
                },
            );
            r.row(
                10,
                "| `\"Line 1\\nLine 2\"` (contains C0 control `U+000A`) | refused (control character) |",
                || {
                    ensure!(
                        !order::is_valid_delivery_note("Line 1\nLine 2")
                            && place_with_note(Some("Line 1\nLine 2".to_owned()))
                                == Err(PlacementRefusal::OrderRequestInvalid(vec![
                                    PlacementViolation::DeliveryNoteInvalid
                                ])),
                        "C0 control U+000A refused"
                    );
                    Ok(())
                },
            );
            r.row(
                11,
                "| `\"Ring\\u{007F}bell\"` (contains DEL control `U+007F`) | refused (control character) |",
                || {
                    ensure!(
                        !order::is_valid_delivery_note("Ring\u{007F}bell")
                            && place_with_note(Some("Ring\u{007F}bell".to_owned()))
                                == Err(PlacementRefusal::OrderRequestInvalid(vec![
                                    PlacementViolation::DeliveryNoteInvalid
                                ])),
                        "DEL control U+007F refused"
                    );
                    Ok(())
                },
            );
            r.row(
                12,
                "| `\"Ring\\u{0085}bell\"` (contains C1 control `U+0085`) | refused (control character) |",
                || {
                    ensure!(
                        !order::is_valid_delivery_note("Ring\u{0085}bell")
                            && place_with_note(Some("Ring\u{0085}bell".to_owned()))
                                == Err(PlacementRefusal::OrderRequestInvalid(vec![
                                    PlacementViolation::DeliveryNoteInvalid
                                ])),
                        "C1 control U+0085 refused"
                    );
                    Ok(())
                },
            );
        }),
        // BR-GEN-003: 7 rows
        rule("BR-GEN-003", |r| {
            r.row(1, "| omitted | `20` | allowed |", || {
                ensure!(
                    PageSize::parse_optional(None).map(PageSize::get) == Ok(20),
                    "omitted page size defaults to 20"
                );
                Ok(())
            });
            r.row(2, "| `1` | `1` | allowed |", || {
                ensure!(
                    PageSize::parse_optional(Some("1")).map(PageSize::get) == Ok(1),
                    "page size 1 allowed"
                );
                Ok(())
            });
            r.row(3, "| `20` | `20` | allowed |", || {
                ensure!(
                    PageSize::parse_optional(Some("20")).map(PageSize::get) == Ok(20),
                    "page size 20 allowed"
                );
                Ok(())
            });
            r.row(4, "| `100` | `100` | allowed |", || {
                ensure!(
                    PageSize::parse_optional(Some("100")).map(PageSize::get) == Ok(100),
                    "page size 100 allowed"
                );
                Ok(())
            });
            r.row(
                5,
                "| `0` | `none` | refused (page size below minimum `1`) |",
                || {
                    ensure!(
                        PageSize::parse_optional(Some("0")) == Err(PageLimitOutOfBounds),
                        "page size 0 refused"
                    );
                    Ok(())
                },
            );
            r.row(
                6,
                "| `-5` | `none` | refused (page size below minimum `1`) |",
                || {
                    ensure!(
                        PageSize::parse_optional(Some("-5")) == Err(PageLimitOutOfBounds),
                        "page size -5 refused"
                    );
                    Ok(())
                },
            );
            r.row(
                7,
                "| `101` | `none` | refused (page size above maximum `100`) |",
                || {
                    ensure!(
                        PageSize::parse_optional(Some("101")) == Err(PageLimitOutOfBounds),
                        "page size 101 refused"
                    );
                    Ok(())
                },
            );
        }),
        // BR-GEN-004: 6 rows
        rule("BR-GEN-004", |r| {
            let three_pears = || {
                vec![
                    Product {
                        code: "PEAR-A".to_owned(),
                        version: 1,
                        name: "Pear A".to_owned(),
                        selling_method: SellingMethod::Weighed,
                        price_cents: 250,
                        offer_status: OfferStatus::OnOffer,
                    },
                    Product {
                        code: "PEAR-B".to_owned(),
                        version: 1,
                        name: "Pear B".to_owned(),
                        selling_method: SellingMethod::Weighed,
                        price_cents: 250,
                        offer_status: OfferStatus::OnOffer,
                    },
                    Product {
                        code: "PEAR-C".to_owned(),
                        version: 1,
                        name: "Pear C".to_owned(),
                        selling_method: SellingMethod::Weighed,
                        price_cents: 250,
                        offer_status: OfferStatus::OnOffer,
                    },
                ]
            };
            r.row(
                1,
                "| Catalogue (search `\"pear\"`, ascending product name) | `[PEAR-A, PEAR-B, PEAR-C]` (`3` entries) | `2` | omitted | `[PEAR-A, PEAR-B]`, next-page cursor bound to `PEAR-B`, search `\"pear\"`, ascending product name | allowed |",
                || {
                    let q = OfferedCatalogueQuery::validate(Some("pear"), None, None, Some("2"), None)
                        .map_err(|e| format!("{e:?}"))?;
                    let page = browse_offered_catalogue(&three_pears(), &q);
                    let codes: Vec<&str> = page.items.iter().map(|p| p.code.as_str()).collect();
                    ensure!(
                        codes == ["PEAR-A", "PEAR-B"] && page.next_cursor.is_some(),
                        "page 1 returns [PEAR-A, PEAR-B] + next_cursor"
                    );
                    Ok(())
                },
            );
            r.row(
                2,
                "| Catalogue (search `\"pear\"`, ascending product name) | `[PEAR-A, PEAR-B, PEAR-C]` (`3` entries) | `2` | cursor bound to `PEAR-B`, search `\"pear\"`, ascending product name | `[PEAR-C]`, no next-page cursor | allowed |",
                || {
                    let items = three_pears();
                    let q1 = OfferedCatalogueQuery::validate(Some("pear"), None, None, Some("2"), None)
                        .map_err(|e| format!("{e:?}"))?;
                    let p1 = browse_offered_catalogue(&items, &q1);
                    let q2 = OfferedCatalogueQuery::validate(
                        Some("pear"),
                        None,
                        None,
                        Some("2"),
                        p1.next_cursor.as_deref(),
                    )
                    .map_err(|e| format!("{e:?}"))?;
                    let p2 = browse_offered_catalogue(&items, &q2);
                    let codes: Vec<&str> = p2.items.iter().map(|p| p.code.as_str()).collect();
                    ensure!(
                        codes == ["PEAR-C"] && p2.next_cursor.is_none(),
                        "page 2 returns [PEAR-C] with no next_cursor"
                    );
                    Ok(())
                },
            );
            r.row(
                3,
                "| Catalogue (search `\"pear\"`, ascending product name) | `[PEAR-A, PEAR-B]` (`2` entries, exact page boundary) | `2` | omitted | `[PEAR-A, PEAR-B]`, no next-page cursor | allowed |",
                || {
                    let mut two = three_pears();
                    two.truncate(2);
                    let q = OfferedCatalogueQuery::validate(Some("pear"), None, None, Some("2"), None)
                        .map_err(|e| format!("{e:?}"))?;
                    let page = browse_offered_catalogue(&two, &q);
                    let codes: Vec<&str> = page.items.iter().map(|p| p.code.as_str()).collect();
                    ensure!(
                        codes == ["PEAR-A", "PEAR-B"] && page.next_cursor.is_none(),
                        "exact boundary omits next_cursor"
                    );
                    Ok(())
                },
            );
            r.row(
                4,
                "| Catalogue (search `\"pear\"`, ascending product name) | `[PEAR-A, PEAR-B, PEAR-C]` (`3` entries) | `2` | `\"%%%not-a-valid-cursor%%%\"` | `none` | refused (malformed continuation cursor) |",
                || {
                    ensure!(
                        OfferedCatalogueQuery::validate(
                            Some("pear"),
                            None,
                            None,
                            Some("2"),
                            Some("%%%not-a-valid-cursor%%%"),
                        ) == Err(OfferedCatalogueRefusal::CursorInvalid),
                        "malformed cursor refused"
                    );
                    Ok(())
                },
            );
            r.row(
                5,
                "| Catalogue (search `\"pear\"`, ascending product price) | `[PEAR-A, PEAR-B, PEAR-C]` (`3` entries) | `2` | cursor bound to `PEAR-B`, search `\"pear\"`, ascending product name | `none` | refused (continuation cursor mismatched with active sort order) |",
                || {
                    let q1 = OfferedCatalogueQuery::validate(Some("pear"), None, None, Some("2"), None)
                        .map_err(|e| format!("{e:?}"))?;
                    let cur = q1.encode_cursor("PEAR-B", "Pear B", 250);
                    ensure!(
                        OfferedCatalogueQuery::validate(
                            Some("pear"),
                            None,
                            Some("price_asc"),
                            Some("2"),
                            Some(&cur),
                        ) == Err(OfferedCatalogueRefusal::CursorInvalid),
                        "sort-mismatched cursor refused"
                    );
                    Ok(())
                },
            );
            r.row(
                6,
                "| Catalogue (search `\"apple\"`, ascending product name) | `[PEAR-A, PEAR-B, PEAR-C]` (`3` entries) | `2` | cursor bound to `PEAR-B`, search `\"pear\"`, ascending product name | `none` | refused (continuation cursor mismatched with active filter criteria) |",
                || {
                    let q1 = OfferedCatalogueQuery::validate(Some("pear"), None, None, Some("2"), None)
                        .map_err(|e| format!("{e:?}"))?;
                    let cur = q1.encode_cursor("PEAR-B", "Pear B", 250);
                    ensure!(
                        OfferedCatalogueQuery::validate(
                            Some("apple"),
                            None,
                            None,
                            Some("2"),
                            Some(&cur),
                        ) == Err(OfferedCatalogueRefusal::CursorInvalid),
                        "filter-mismatched cursor refused"
                    );
                    Ok(())
                },
            );
        }),
        // BR-ORD-028: 3 rows
        rule("BR-ORD-028", |r| {
            let mk_prod = |code: &str, name: &str, status: OfferStatus| Product {
                code: code.to_owned(),
                version: 1,
                name: name.to_owned(),
                selling_method: SellingMethod::Weighed,
                price_cents: 250,
                offer_status: status,
            };
            r.row(
                1,
                "| `PEAR-CONF` (`on offer`), `APPL-GALA` (`withdrawn`) | omitted | `[PEAR-CONF]` |",
                || {
                    let items = vec![
                        mk_prod("PEAR-CONF", "Conference pears", OfferStatus::OnOffer),
                        mk_prod("APPL-GALA", "Gala apples", OfferStatus::Withdrawn),
                    ];
                    let q = OfferedCatalogueQuery::validate(None, None, None, None, None)
                        .map_err(|e| format!("{e:?}"))?;
                    let res = browse_offered_catalogue(&items, &q);
                    let codes: Vec<&str> = res.items.iter().map(|p| p.code.as_str()).collect();
                    ensure!(codes == ["PEAR-CONF"], "withdrawn APPL-GALA excluded");
                    Ok(())
                },
            );
            r.row(
                2,
                "| `PEAR-CONF` (`on offer`), `PEAR-BOSC` (`withdrawn`) | `\"pear\"` | `[PEAR-CONF]` (`PEAR-BOSC` excluded because status is `withdrawn`) |",
                || {
                    let items = vec![
                        mk_prod("PEAR-CONF", "Conference pears", OfferStatus::OnOffer),
                        mk_prod("PEAR-BOSC", "Bosc pears", OfferStatus::Withdrawn),
                    ];
                    let q = OfferedCatalogueQuery::validate(Some("pear"), None, None, None, None)
                        .map_err(|e| format!("{e:?}"))?;
                    let res = browse_offered_catalogue(&items, &q);
                    let codes: Vec<&str> = res.items.iter().map(|p| p.code.as_str()).collect();
                    ensure!(codes == ["PEAR-CONF"], "withdrawn PEAR-BOSC excluded");
                    Ok(())
                },
            );
            r.row(
                3,
                "| `APPL-GALA` (`withdrawn`) | `\"gala\"` | `[]` (empty list) |",
                || {
                    let items = vec![mk_prod("APPL-GALA", "Gala apples", OfferStatus::Withdrawn)];
                    let q = OfferedCatalogueQuery::validate(Some("gala"), None, None, None, None)
                        .map_err(|e| format!("{e:?}"))?;
                    let res = browse_offered_catalogue(&items, &q);
                    ensure!(
                        res.items.is_empty(),
                        "empty list when only withdrawn matches"
                    );
                    Ok(())
                },
            );
        }),
        // BR-ORD-029: 9 rows
        rule("BR-ORD-029", |r| {
            let mk_p =
                |code: &str, name: &str, sm: SellingMethod, price: i64, os: OfferStatus| Product {
                    code: code.to_owned(),
                    version: 1,
                    name: name.to_owned(),
                    selling_method: sm,
                    price_cents: price,
                    offer_status: os,
                };
            r.row(
                1,
                "| `PEAR-B` (`\"Pear\"`, `weighed`, `250`, `on offer`), `PEAR-A` (`\"Pear\"`, `weighed`, `250`, `on offer`) | sort omitted (default ascending product name) | `[PEAR-A, PEAR-B]` (name tie broken by ascending lexicographical product code) | allowed |",
                || {
                    let items = vec![
                        mk_p("PEAR-B", "Pear", SellingMethod::Weighed, 250, OfferStatus::OnOffer),
                        mk_p("PEAR-A", "Pear", SellingMethod::Weighed, 250, OfferStatus::OnOffer),
                    ];
                    let q = CatalogueProductsQuery::validate(None, None, None, None, None, None)
                        .map_err(|e| format!("{e:?}"))?;
                    let res = list_catalogue_products(&items, &q);
                    let codes: Vec<&str> = res.items.iter().map(|p| p.code.as_str()).collect();
                    ensure!(codes == ["PEAR-A", "PEAR-B"], "name tie broken by code ASC");
                    Ok(())
                },
            );
            r.row(
                2,
                "| `PEAR-CONF` (`\"Conference pears\"`, `weighed`, `320`, `on offer`), `OIL-OLIV` (`\"Extra virgin olive oil\"`, `unit`, `950`, `on offer`) | search `\"conf\"` | `[PEAR-CONF]` (case-insensitive product name match) | allowed |",
                || {
                    let items = vec![
                        mk_p("PEAR-CONF", "Conference pears", SellingMethod::Weighed, 320, OfferStatus::OnOffer),
                        mk_p("OIL-OLIV", "Extra virgin olive oil", SellingMethod::Unit, 950, OfferStatus::OnOffer),
                    ];
                    let q = CatalogueProductsQuery::validate(Some("conf"), None, None, None, None, None)
                        .map_err(|e| format!("{e:?}"))?;
                    let res = list_catalogue_products(&items, &q);
                    let codes: Vec<&str> = res.items.iter().map(|p| p.code.as_str()).collect();
                    ensure!(codes == ["PEAR-CONF"], "case-insensitive name search");
                    Ok(())
                },
            );
            r.row(
                3,
                "| `PEAR-CONF` (`\"Conference pears\"`, `weighed`, `320`, `on offer`), `OIL-OLIV` (`\"Extra virgin olive oil\"`, `unit`, `950`, `on offer`) | search `\"oil-\"` | `[OIL-OLIV]` (case-insensitive product code match) | allowed |",
                || {
                    let items = vec![
                        mk_p("PEAR-CONF", "Conference pears", SellingMethod::Weighed, 320, OfferStatus::OnOffer),
                        mk_p("OIL-OLIV", "Extra virgin olive oil", SellingMethod::Unit, 950, OfferStatus::OnOffer),
                    ];
                    let q = CatalogueProductsQuery::validate(Some("oil-"), None, None, None, None, None)
                        .map_err(|e| format!("{e:?}"))?;
                    let res = list_catalogue_products(&items, &q);
                    let codes: Vec<&str> = res.items.iter().map(|p| p.code.as_str()).collect();
                    ensure!(codes == ["OIL-OLIV"], "case-insensitive code search");
                    Ok(())
                },
            );
            r.row(
                4,
                "| `PEAR-CONF` (`weighed`, `on offer`), `PEAR-BOSC` (`weighed`, `withdrawn`), `OIL-OLIV` (`unit`, `withdrawn`) | selling method `weighed`, offer status `withdrawn` (merchandiser query) | `[PEAR-BOSC]` | allowed |",
                || {
                    let items = vec![
                        mk_p("PEAR-CONF", "Conference pears", SellingMethod::Weighed, 320, OfferStatus::OnOffer),
                        mk_p("PEAR-BOSC", "Bosc pears", SellingMethod::Weighed, 320, OfferStatus::Withdrawn),
                        mk_p("OIL-OLIV", "Olive oil", SellingMethod::Unit, 950, OfferStatus::Withdrawn),
                    ];
                    let q = CatalogueProductsQuery::validate(
                        None,
                        Some("withdrawn"),
                        Some("weighed"),
                        None,
                        None,
                        None,
                    )
                    .map_err(|e| format!("{e:?}"))?;
                    let res = list_catalogue_products(&items, &q);
                    let codes: Vec<&str> = res.items.iter().map(|p| p.code.as_str()).collect();
                    ensure!(codes == ["PEAR-BOSC"], "combined selling_method + offer_status");
                    Ok(())
                },
            );
            r.row(
                5,
                "| `PEAR-CONF` (`280`), `APPL-GALA` (`280`), `OIL-OLIV` (`950`) | sort ascending product price | `[APPL-GALA, PEAR-CONF, OIL-OLIV]` (price tie broken by ascending lexicographical product code) | allowed |",
                || {
                    let items = vec![
                        mk_p("PEAR-CONF", "Conference pears", SellingMethod::Weighed, 280, OfferStatus::OnOffer),
                        mk_p("APPL-GALA", "Gala apples", SellingMethod::Weighed, 280, OfferStatus::OnOffer),
                        mk_p("OIL-OLIV", "Olive oil", SellingMethod::Unit, 950, OfferStatus::OnOffer),
                    ];
                    let q = CatalogueProductsQuery::validate(
                        None,
                        None,
                        None,
                        Some("price_asc"),
                        None,
                        None,
                    )
                    .map_err(|e| format!("{e:?}"))?;
                    let res = list_catalogue_products(&items, &q);
                    let codes: Vec<&str> = res.items.iter().map(|p| p.code.as_str()).collect();
                    ensure!(
                        codes == ["APPL-GALA", "PEAR-CONF", "OIL-OLIV"],
                        "price_asc tie broken by code ASC"
                    );
                    Ok(())
                },
            );
            r.row(
                6,
                "| `PEAR-CONF` (`280`), `APPL-GALA` (`280`), `OIL-OLIV` (`950`) | sort descending product price | `[OIL-OLIV, APPL-GALA, PEAR-CONF]` (price tie broken by ascending lexicographical product code) | allowed |",
                || {
                    let items = vec![
                        mk_p("PEAR-CONF", "Conference pears", SellingMethod::Weighed, 280, OfferStatus::OnOffer),
                        mk_p("APPL-GALA", "Gala apples", SellingMethod::Weighed, 280, OfferStatus::OnOffer),
                        mk_p("OIL-OLIV", "Olive oil", SellingMethod::Unit, 950, OfferStatus::OnOffer),
                    ];
                    let q = CatalogueProductsQuery::validate(
                        None,
                        None,
                        None,
                        Some("price_desc"),
                        None,
                        None,
                    )
                    .map_err(|e| format!("{e:?}"))?;
                    let res = list_catalogue_products(&items, &q);
                    let codes: Vec<&str> = res.items.iter().map(|p| p.code.as_str()).collect();
                    ensure!(
                        codes == ["OIL-OLIV", "APPL-GALA", "PEAR-CONF"],
                        "price_desc tie broken by code ASC"
                    );
                    Ok(())
                },
            );
            r.row(
                7,
                "| `PEAR-CONF` (`weighed`, `on offer`) | selling method `\"bulk\"` | `none` | refused (unknown selling-method filter) |",
                || {
                    ensure!(
                        CatalogueProductsQuery::validate(None, None, Some("bulk"), None, None, None)
                            == Err(CatalogueProductsRefusal::SellingMethodUnknown),
                        "unknown selling_method refused"
                    );
                    Ok(())
                },
            );
            r.row(
                8,
                "| `PEAR-CONF` (`weighed`, `on offer`) | offer status `\"archived\"` (merchandiser query) | `none` | refused (unknown offer-status filter) |",
                || {
                    ensure!(
                        CatalogueProductsQuery::validate(None, Some("archived"), None, None, None, None)
                            == Err(CatalogueProductsRefusal::OfferStatusUnknown),
                        "unknown offer_status refused"
                    );
                    Ok(())
                },
            );
            r.row(
                9,
                "| `PEAR-CONF` (`weighed`, `on offer`) | sort `\"newest\"` | `none` | refused (unknown catalogue sort order) |",
                || {
                    ensure!(
                        CatalogueProductsQuery::validate(None, None, None, Some("newest"), None, None)
                            == Err(CatalogueProductsRefusal::SortOrderUnknown),
                        "unknown sort refused"
                    );
                    Ok(())
                },
            );
        }),
        // BR-ORD-030: 8 rows
        rule("BR-ORD-030", |r| {
            let mk_ord = |num: &str,
                          stage: OrderStage,
                          placed_at: chrono::DateTime<chrono::Utc>,
                          delivery_date: chrono::NaiveDate,
                          cutoff: chrono::DateTime<chrono::Utc>,
                          pay_status: PaymentDisplayStatus| {
                let mut o = place_worked_order();
                o.order_number = num.to_owned();
                o.customer_id = "CUST-1".to_owned();
                o.placed_at = placed_at;
                o.delivery_date = delivery_date;
                o.order_cut_off = cutoff;
                o.stage = stage;
                o.payment = PaymentFacts {
                    status: pay_status,
                    latest_decline_reason: None,
                    authorized_cents: None,
                    captured_cents: None,
                    released_cents: None,
                };
                o
            };
            r.row(
                1,
                "| `O-1001` (placed `10:00`), `O-1002` (placed `10:00`) | sort omitted (default descending placement timestamp) | `[O-1002, O-1001]` (timestamp tie broken by descending lexicographical order number) | allowed |",
                || {
                    let t = ts("2026-04-10T10:00:00Z");
                    let cutoff = ts("2026-04-11T19:00:00Z");
                    let orders = vec![
                        mk_ord("O-1001", OrderStage::Confirmed { confirmed_at: t }, t, d("2026-04-12"), cutoff, PaymentDisplayStatus::Authorized),
                        mk_ord("O-1002", OrderStage::Confirmed { confirmed_at: t }, t, d("2026-04-12"), cutoff, PaymentDisplayStatus::Authorized),
                    ];
                    let q = CustomerOrdersQuery::validate("CUST-1", None, None, None, None, None)
                        .map_err(|e| format!("{e:?}"))?;
                    let res = list_customer_orders(&orders, &q, t);
                    let nums: Vec<&str> = res.items.iter().map(|o| o.order_number.as_str()).collect();
                    ensure!(nums == ["O-1002", "O-1001"], "placed_at tie broken by order_number DESC");
                    Ok(())
                },
            );
            r.row(
                2,
                "| `O-1001` (delivery `2026-04-12`), `O-1003` (delivery `2026-04-12`), `O-1002` (delivery `2026-04-13`) | sort ascending delivery date | `[O-1003, O-1001, O-1002]` (delivery-date tie broken by descending lexicographical order number) | allowed |",
                || {
                    let t = ts("2026-04-10T10:00:00Z");
                    let cutoff = ts("2026-04-11T19:00:00Z");
                    let orders = vec![
                        mk_ord("O-1001", OrderStage::Confirmed { confirmed_at: t }, t, d("2026-04-12"), cutoff, PaymentDisplayStatus::Authorized),
                        mk_ord("O-1003", OrderStage::Confirmed { confirmed_at: t }, t, d("2026-04-12"), cutoff, PaymentDisplayStatus::Authorized),
                        mk_ord("O-1002", OrderStage::Confirmed { confirmed_at: t }, t, d("2026-04-13"), cutoff, PaymentDisplayStatus::Authorized),
                    ];
                    let q = CustomerOrdersQuery::validate(
                        "CUST-1",
                        None,
                        None,
                        Some("delivery_date_asc"),
                        None,
                        None,
                    )
                    .map_err(|e| format!("{e:?}"))?;
                    let res = list_customer_orders(&orders, &q, t);
                    let nums: Vec<&str> = res.items.iter().map(|o| o.order_number.as_str()).collect();
                    ensure!(
                        nums == ["O-1003", "O-1001", "O-1002"],
                        "delivery_date_asc tie broken by order_number DESC"
                    );
                    Ok(())
                },
            );
            r.row(
                3,
                "| `O-1001` (`confirmed`), `O-1002` (`delivered`) | search `\"o-1002\"` | `[O-1002]` (case-insensitive order number match) | allowed |",
                || {
                    let t = ts("2026-04-10T10:00:00Z");
                    let cutoff = ts("2026-04-11T19:00:00Z");
                    let orders = vec![
                        mk_ord("O-1001", OrderStage::Confirmed { confirmed_at: t }, t, d("2026-04-12"), cutoff, PaymentDisplayStatus::Authorized),
                        mk_ord(
                            "O-1002",
                            OrderStage::Delivered {
                                confirmed_at: t,
                                final_merchandise_total_cents: 1889,
                                final_total_cents: 2379,
                                carrier_id: "CARR-1".to_owned(),
                                tracking_number: "TRK-1".to_owned(),
                                handed_over_at: cutoff,
                                delivered_at: cutoff,
                            },
                            t,
                            d("2026-04-12"),
                            cutoff,
                            PaymentDisplayStatus::Captured,
                        ),
                    ];
                    let q = CustomerOrdersQuery::validate(
                        "CUST-1",
                        Some("o-1002"),
                        None,
                        None,
                        None,
                        None,
                    )
                    .map_err(|e| format!("{e:?}"))?;
                    let res = list_customer_orders(&orders, &q, t);
                    let nums: Vec<&str> = res.items.iter().map(|o| o.order_number.as_str()).collect();
                    ensure!(nums == ["O-1002"], "case-insensitive order_number match");
                    Ok(())
                },
            );
            r.row(
                4,
                "| `O-1001` (`confirmed`), `O-1002` (`delivered`) | stage `confirmed` | `[O-1001]` | allowed |",
                || {
                    let t = ts("2026-04-10T10:00:00Z");
                    let cutoff = ts("2026-04-11T19:00:00Z");
                    let orders = vec![
                        mk_ord("O-1001", OrderStage::Confirmed { confirmed_at: t }, t, d("2026-04-12"), cutoff, PaymentDisplayStatus::Authorized),
                        mk_ord(
                            "O-1002",
                            OrderStage::Delivered {
                                confirmed_at: t,
                                final_merchandise_total_cents: 1889,
                                final_total_cents: 2379,
                                carrier_id: "CARR-1".to_owned(),
                                tracking_number: "TRK-1".to_owned(),
                                handed_over_at: cutoff,
                                delivered_at: cutoff,
                            },
                            t,
                            d("2026-04-12"),
                            cutoff,
                            PaymentDisplayStatus::Captured,
                        ),
                    ];
                    let q = CustomerOrdersQuery::validate(
                        "CUST-1",
                        None,
                        Some("confirmed"),
                        None,
                        None,
                        None,
                    )
                    .map_err(|e| format!("{e:?}"))?;
                    let res = list_customer_orders(&orders, &q, t);
                    let nums: Vec<&str> = res.items.iter().map(|o| o.order_number.as_str()).collect();
                    ensure!(nums == ["O-1001"], "stage confirmed filter");
                    Ok(())
                },
            );
            r.row(
                5,
                "| `O-1001` (`confirmed`, cut-off `2026-04-11T19:00:00Z`) | Shop time `2026-04-11T18:59:59Z` (strictly before cut-off) | cancellation eligible (`true`), final total omitted | allowed |",
                || {
                    let placed = ts("2026-04-10T10:00:00Z");
                    let cutoff = ts("2026-04-11T19:00:00Z");
                    let orders = vec![mk_ord(
                        "O-1001",
                        OrderStage::Confirmed { confirmed_at: placed },
                        placed,
                        d("2026-04-12"),
                        cutoff,
                        PaymentDisplayStatus::Authorized,
                    )];
                    let q = CustomerOrdersQuery::validate("CUST-1", None, None, None, None, None)
                        .map_err(|e| format!("{e:?}"))?;
                    let res = list_customer_orders(&orders, &q, ts("2026-04-11T18:59:59Z"));
                    ensure!(
                        res.items[0].cancellable && res.items[0].final_total_cents.is_none(),
                        "strictly before cut-off -> cancellable=true, final_total=None"
                    );
                    Ok(())
                },
            );
            r.row(
                6,
                "| `O-1001` (`confirmed`, cut-off `2026-04-11T19:00:00Z`), `O-1002` (`finalized`, final total `2379`) | Shop time `2026-04-11T19:00:00Z` (at exact cut-off) | `O-1001`: cancellation ineligible (`false`), final total omitted; `O-1002`: cancellation ineligible (`false`), final total `2379` | allowed |",
                || {
                    let placed = ts("2026-04-10T10:00:00Z");
                    let cutoff = ts("2026-04-11T19:00:00Z");
                    let orders = vec![
                        mk_ord(
                            "O-1001",
                            OrderStage::Confirmed { confirmed_at: placed },
                            placed,
                            d("2026-04-12"),
                            cutoff,
                            PaymentDisplayStatus::Authorized,
                        ),
                        mk_ord(
                            "O-1002",
                            OrderStage::Finalized {
                                confirmed_at: placed,
                                final_merchandise_total_cents: 1889,
                                final_total_cents: 2379,
                            },
                            placed,
                            d("2026-04-12"),
                            cutoff,
                            PaymentDisplayStatus::Captured,
                        ),
                    ];
                    let q = CustomerOrdersQuery::validate("CUST-1", None, None, None, None, None)
                        .map_err(|e| format!("{e:?}"))?;
                    let res = list_customer_orders(&orders, &q, cutoff);
                    ensure!(
                        res.items[0].order_number == "O-1002"
                            && !res.items[0].cancellable
                            && res.items[0].final_total_cents == Some(2379)
                            && res.items[1].order_number == "O-1001"
                            && !res.items[1].cancellable
                            && res.items[1].final_total_cents.is_none(),
                        "at exact cut-off -> cancellable=false, final_total coherent with stage"
                    );
                    Ok(())
                },
            );
            r.row(
                7,
                "| `O-1001` (`confirmed`) | stage `\"shipped\"` | `none` | refused (unknown order stage filter) |",
                || {
                    ensure!(
                        CustomerOrdersQuery::validate("CUST-1", None, Some("shipped"), None, None, None)
                            == Err(CustomerOrdersRefusal::OrderStageUnknown),
                        "unknown stage refused"
                    );
                    Ok(())
                },
            );
            r.row(
                8,
                "| `O-1001` (`confirmed`) | sort `\"amount descending\"` | `none` | refused (unknown customer order sort order) |",
                || {
                    ensure!(
                        CustomerOrdersQuery::validate(
                            "CUST-1",
                            None,
                            None,
                            Some("amount descending"),
                            None,
                            None,
                        ) == Err(CustomerOrdersRefusal::SortOrderUnknown),
                        "unknown customer order sort refused"
                    );
                    Ok(())
                },
            );
        }),
    ]
}

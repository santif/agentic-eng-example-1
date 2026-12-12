//! Deterministic Shipping business rule example verification (BR-SHP-001..017, 78 rows).
//! @implements ADR-0010, BR-SHP-001, BR-SHP-002, BR-SHP-003, BR-SHP-004, BR-SHP-005, BR-SHP-006, BR-SHP-007, BR-SHP-008, BR-SHP-009, BR-SHP-010, BR-SHP-011, BR-SHP-012, BR-SHP-013, BR-SHP-014, BR-SHP-015, BR-SHP-016, BR-SHP-017

use shipping_domain::queries::{
    CarrierShipmentsQuery, CarrierShipmentsRefusal, is_carrier_visible, list_carrier_shipments,
};
use shipping_domain::shipment::{
    self, DeliveryAddress, DeliveryOutcomeInput, DeliveryOutcomeRefusal, DispatchError,
    DispatchRefusal, EscalationKind, FailureReason, PickLineInput, PickRefusal, PickingViolation,
    Quantity, SellingMethod, Shipment, ShipmentLine, ShipmentStage, ShippingEvent,
};

use crate::{RuleOutcome, d, ensure, rule, ts};

fn addr() -> DeliveryAddress {
    DeliveryAddress {
        recipient_name: "Ada Lovelace".to_owned(),
        street_and_number: "12 High St".to_owned(),
        city: "London".to_owned(),
        postcode: "SW1A 1AA".to_owned(),
    }
}

fn three_line_shipment() -> Shipment {
    shipment::create_shipment(
        "O-1001".to_owned(),
        d("2026-03-04"),
        ts("2026-03-03T20:00:00Z"),
        addr(),
        None,
        vec![
            ShipmentLine {
                product_code: "PEAR-CONF".to_owned(),
                product_name: "Conference pears".to_owned(),
                selling_method: SellingMethod::Weighed,
                requested_quantity: Quantity::Grams(500),
                picked_quantity: None,
            },
            ShipmentLine {
                product_code: "APPL-GALA".to_owned(),
                product_name: "Gala apples".to_owned(),
                selling_method: SellingMethod::Weighed,
                requested_quantity: Quantity::Grams(500),
                picked_quantity: None,
            },
            ShipmentLine {
                product_code: "OIL-OLIV-1L".to_owned(),
                product_name: "Olive oil, 1 litre".to_owned(),
                selling_method: SellingMethod::Unit,
                requested_quantity: Quantity::Pieces(2),
                picked_quantity: None,
            },
        ],
    )
}

fn two_line_weighed_shipment() -> Shipment {
    shipment::create_shipment(
        "O-1001".to_owned(),
        d("2026-03-04"),
        ts("2026-03-03T20:00:00Z"),
        addr(),
        None,
        vec![
            ShipmentLine {
                product_code: "PEAR-CONF".to_owned(),
                product_name: "Conference pears".to_owned(),
                selling_method: SellingMethod::Weighed,
                requested_quantity: Quantity::Grams(500),
                picked_quantity: None,
            },
            ShipmentLine {
                product_code: "APPL-GALA".to_owned(),
                product_name: "Gala apples".to_owned(),
                selling_method: SellingMethod::Weighed,
                requested_quantity: Quantity::Grams(500),
                picked_quantity: None,
            },
        ],
    )
}

fn picked_shipment() -> Shipment {
    let s = three_line_shipment();
    shipment::pick(
        Some(&s),
        &[
            PickLineInput {
                product_code: "PEAR-CONF".to_owned(),
                picked_quantity: Quantity::Grams(540),
            },
            PickLineInput {
                product_code: "APPL-GALA".to_owned(),
                picked_quantity: Quantity::Grams(0),
            },
            PickLineInput {
                product_code: "OIL-OLIV-1L".to_owned(),
                picked_quantity: Quantity::Pieces(2),
            },
        ],
        ts("2026-03-04T07:40:00Z"),
    )
    .expect("pick")
    .0
}

fn dispatched_shipment(recorded_at: &str) -> Shipment {
    let p = picked_shipment();
    shipment::dispatch(
        Some(&p),
        "C-1",
        "TRACK-22",
        ts("2026-03-04T08:30:00Z"),
        false,
        ts(recorded_at),
    )
    .expect("dispatch")
    .0
}

fn weighed_line(grams: i32) -> ShipmentLine {
    ShipmentLine {
        product_code: "PEAR-CONF".to_owned(),
        product_name: "Pears".to_owned(),
        selling_method: SellingMethod::Weighed,
        requested_quantity: Quantity::Grams(grams),
        picked_quantity: None,
    }
}

pub(crate) fn run_rules() -> Vec<RuleOutcome> {
    vec![
        // BR-SHP-001: 2 rows
        rule("BR-SHP-001", |r| {
            r.row(
                1,
                "| Initial | Create one shipment in `awaiting picking` |",
                || {
                    let (s, created) = shipment::on_order_confirmed(
                        None,
                        "O-1001".to_owned(),
                        d("2026-03-04"),
                        ts("2026-03-03T20:00:00Z"),
                        addr(),
                        None,
                        three_line_shipment().lines,
                    );
                    ensure!(
                        created && s.stage == ShipmentStage::AwaitingPicking && s.version == 1,
                        "initial OrderConfirmed creates shipment in AwaitingPicking"
                    );
                    Ok(())
                },
            );
            r.row(
                2,
                "| Existing shipment in any stage | Preserve existing shipment |",
                || {
                    let existing = picked_shipment();
                    let (preserved, created) = shipment::on_order_confirmed(
                        Some(&existing),
                        "O-1001".to_owned(),
                        d("2026-03-04"),
                        ts("2026-03-03T20:00:00Z"),
                        addr(),
                        None,
                        three_line_shipment().lines,
                    );
                    ensure!(
                        !created
                            && preserved == existing
                            && matches!(preserved.stage, ShipmentStage::Picked { .. }),
                        "existing shipment in any stage must be preserved"
                    );
                    Ok(())
                },
            );
        }),
        // BR-SHP-002: 3 rows
        rule("BR-SHP-002", |r| {
            let valid_picks = || {
                vec![
                    PickLineInput {
                        product_code: "PEAR-CONF".to_owned(),
                        picked_quantity: Quantity::Grams(500),
                    },
                    PickLineInput {
                        product_code: "APPL-GALA".to_owned(),
                        picked_quantity: Quantity::Grams(500),
                    },
                    PickLineInput {
                        product_code: "OIL-OLIV-1L".to_owned(),
                        picked_quantity: Quantity::Pieces(2),
                    },
                ]
            };
            r.row(1, "| `awaiting picking` | Tuesday `19:59` (`< Tuesday 20:00`) | refused (prior to cut-off) |", || {
                let s = three_line_shipment();
                ensure!(
                    matches!(
                        shipment::pick(Some(&s), &valid_picks(), ts("2026-03-03T19:59:00Z")),
                        Err(PickRefusal::OrderCutOffNotReached(_))
                    ),
                    "19:59 < 20:00 must refuse picking"
                );
                ensure!(
                    shipment::picking_list(&[s], ts("2026-03-03T19:59:00Z")).is_empty(),
                    "picking list before cut-off must exclude shipment"
                );
                Ok(())
            });
            r.row(
                2,
                "| `awaiting picking` | Tuesday `20:00` (`>= Tuesday 20:00`) | allowed |",
                || {
                    let s = three_line_shipment();
                    ensure!(
                        shipment::picking_list(
                            std::slice::from_ref(&s),
                            ts("2026-03-03T20:00:00Z")
                        )
                        .len()
                            == 1,
                        "picking list at 20:00 includes shipment"
                    );
                    ensure!(
                        shipment::pick(Some(&s), &valid_picks(), ts("2026-03-03T20:00:00Z"))
                            .is_ok(),
                        "at exact cut-off 20:00 must allow picking"
                    );
                    Ok(())
                },
            );
            r.row(3, "| `cancelled` | Wednesday `07:40` (`>= Tuesday 20:00`) | refused (stage is `cancelled`) |", || {
                let (can, _) =
                    shipment::cancel_shipment(&three_line_shipment(), ts("2026-03-03T19:00:00Z"));
                ensure!(
                    shipment::pick(Some(&can), &valid_picks(), ts("2026-03-04T07:40:00Z"))
                        == Err(PickRefusal::ShipmentNotAwaitingPicking("cancelled")),
                    "cancelled shipment past cut-off must refuse picking"
                );
                Ok(())
            });
        }),
        // BR-SHP-003: 3 rows
        rule("BR-SHP-003", |r| {
            r.row(1, "| `50 g` | `5 g` | `55 g` |", || {
                ensure!(
                    weighed_line(50).upper_weight_limit_grams() == Some(55),
                    "50g -> tol 5g, upper 55g"
                );
                Ok(())
            });
            r.row(2, "| `500 g` | `50 g` | `550 g` |", || {
                ensure!(
                    weighed_line(500).upper_weight_limit_grams() == Some(550),
                    "500g -> tol 50g, upper 550g"
                );
                Ok(())
            });
            r.row(3, "| `10,000 g` | `1,000 g` | `11,000 g` |", || {
                ensure!(
                    weighed_line(10_000).upper_weight_limit_grams() == Some(11_000),
                    "10000g -> tol 1000g, upper 11000g"
                );
                Ok(())
            });
        }),
        // BR-SHP-004: 3 rows
        rule("BR-SHP-004", |r| {
            let one_weighed = || {
                shipment::create_shipment(
                    "O-W".to_owned(),
                    d("2026-03-04"),
                    ts("2026-03-03T20:00:00Z"),
                    addr(),
                    None,
                    vec![weighed_line(500)],
                )
            };
            r.row(
                1,
                "| `0 g`, `430 g`, `500 g`, `540 g`, `550 g` | allowed |",
                || {
                    let s = one_weighed();
                    for g in [0, 430, 500, 540, 550] {
                        ensure!(
                            shipment::pick(
                                Some(&s),
                                &[PickLineInput {
                                    product_code: "PEAR-CONF".to_owned(),
                                    picked_quantity: Quantity::Grams(g),
                                }],
                                ts("2026-03-04T07:40:00Z"),
                            )
                            .is_ok(),
                            format!("{g}g must be allowed for 500g requested (upper 550g)")
                        );
                    }
                    Ok(())
                },
            );
            r.row(
                2,
                "| `551 g` | refused (exceeds `550 g` upper weight limit) |",
                || {
                    let s = one_weighed();
                    ensure!(
                        shipment::pick(
                            Some(&s),
                            &[PickLineInput {
                                product_code: "PEAR-CONF".to_owned(),
                                picked_quantity: Quantity::Grams(551),
                            }],
                            ts("2026-03-04T07:40:00Z"),
                        ) == Err(PickRefusal::PickingResultInvalid(vec![
                            PickingViolation::WeightOutOfBounds {
                                product_code: "PEAR-CONF".to_owned(),
                                upper_weight_limit_grams: 550,
                            }
                        ])),
                        "551g exceeds 550g upper limit"
                    );
                    Ok(())
                },
            );
            r.row(
                3,
                "| `2 pieces` | refused (weighed line requires grams) |",
                || {
                    let s = one_weighed();
                    ensure!(
                        shipment::pick(
                            Some(&s),
                            &[PickLineInput {
                                product_code: "PEAR-CONF".to_owned(),
                                picked_quantity: Quantity::Pieces(2),
                            }],
                            ts("2026-03-04T07:40:00Z"),
                        ) == Err(PickRefusal::PickingResultInvalid(vec![
                            PickingViolation::WeightRequired {
                                product_code: "PEAR-CONF".to_owned(),
                                upper_weight_limit_grams: 550,
                            }
                        ])),
                        "pieces on weighed line must be refused"
                    );
                    Ok(())
                },
            );
        }),
        // BR-SHP-005: 3 rows
        rule("BR-SHP-005", |r| {
            let one_unit = || {
                shipment::create_shipment(
                    "O-U".to_owned(),
                    d("2026-03-04"),
                    ts("2026-03-03T20:00:00Z"),
                    addr(),
                    None,
                    vec![ShipmentLine {
                        product_code: "OIL-OLIV-1L".to_owned(),
                        product_name: "Olive oil".to_owned(),
                        selling_method: SellingMethod::Unit,
                        requested_quantity: Quantity::Pieces(2),
                        picked_quantity: None,
                    }],
                )
            };
            r.row(1, "| `0 pieces`, `1 piece`, `2 pieces` | allowed |", || {
                let s = one_unit();
                for p in [0, 1, 2] {
                    ensure!(
                        shipment::pick(
                            Some(&s),
                            &[PickLineInput {
                                product_code: "OIL-OLIV-1L".to_owned(),
                                picked_quantity: Quantity::Pieces(p),
                            }],
                            ts("2026-03-04T07:40:00Z"),
                        )
                        .is_ok(),
                        format!("{p} pieces must be allowed for 2 requested")
                    );
                }
                Ok(())
            });
            r.row(
                2,
                "| `3 pieces` | refused (exceeds requested `2 pieces`) |",
                || {
                    let s = one_unit();
                    ensure!(
                        shipment::pick(
                            Some(&s),
                            &[PickLineInput {
                                product_code: "OIL-OLIV-1L".to_owned(),
                                picked_quantity: Quantity::Pieces(3),
                            }],
                            ts("2026-03-04T07:40:00Z"),
                        ) == Err(PickRefusal::PickingResultInvalid(vec![
                            PickingViolation::PieceCountOutOfBounds {
                                product_code: "OIL-OLIV-1L".to_owned(),
                                requested_pieces: 2,
                            }
                        ])),
                        "3 pieces exceeds requested 2 pieces"
                    );
                    Ok(())
                },
            );
            r.row(
                3,
                "| `500 g` | refused (unit line requires pieces) |",
                || {
                    let s = one_unit();
                    ensure!(
                        shipment::pick(
                            Some(&s),
                            &[PickLineInput {
                                product_code: "OIL-OLIV-1L".to_owned(),
                                picked_quantity: Quantity::Grams(500),
                            }],
                            ts("2026-03-04T07:40:00Z"),
                        ) == Err(PickRefusal::PickingResultInvalid(vec![
                            PickingViolation::PieceCountRequired {
                                product_code: "OIL-OLIV-1L".to_owned(),
                                requested_pieces: 2,
                            }
                        ])),
                        "grams on unit line must be refused"
                    );
                    Ok(())
                },
            );
        }),
        // BR-SHP-006: 4 rows
        rule("BR-SHP-006", |r| {
            r.row(
                1,
                "| `PEAR-CONF: 540 g`, `APPL-GALA: 0 g` | allowed |",
                || {
                    let s = two_line_weighed_shipment();
                    ensure!(
                        shipment::pick(
                            Some(&s),
                            &[
                                PickLineInput {
                                    product_code: "PEAR-CONF".to_owned(),
                                    picked_quantity: Quantity::Grams(540),
                                },
                                PickLineInput {
                                    product_code: "APPL-GALA".to_owned(),
                                    picked_quantity: Quantity::Grams(0),
                                },
                            ],
                            ts("2026-03-04T07:40:00Z"),
                        )
                        .is_ok(),
                        "exact 1-to-1 lines allowed"
                    );
                    Ok(())
                },
            );
            r.row(2, "| `PEAR-CONF: 540 g` (strict subset of shipment lines) | refused (covers fewer product codes than the shipment contains) |", || {
                let s = two_line_weighed_shipment();
                ensure!(
                    shipment::pick(
                        Some(&s),
                        &[PickLineInput {
                            product_code: "PEAR-CONF".to_owned(),
                            picked_quantity: Quantity::Grams(540),
                        }],
                        ts("2026-03-04T07:40:00Z"),
                    ) == Err(PickRefusal::PickingResultInvalid(vec![
                        PickingViolation::LineNotCovered("APPL-GALA".to_owned())
                    ])),
                    "missing APPL-GALA refused"
                );
                Ok(())
            });
            r.row(3, "| `PEAR-CONF: 540 g`, `PEAR-CONF: 500 g`, `APPL-GALA: 0 g` | refused (duplicate product code) |", || {
                let s = two_line_weighed_shipment();
                ensure!(
                    shipment::pick(
                        Some(&s),
                        &[
                            PickLineInput {
                                product_code: "PEAR-CONF".to_owned(),
                                picked_quantity: Quantity::Grams(540),
                            },
                            PickLineInput {
                                product_code: "PEAR-CONF".to_owned(),
                                picked_quantity: Quantity::Grams(500),
                            },
                            PickLineInput {
                                product_code: "APPL-GALA".to_owned(),
                                picked_quantity: Quantity::Grams(0),
                            },
                        ],
                        ts("2026-03-04T07:40:00Z"),
                    ) == Err(PickRefusal::PickingResultInvalid(vec![
                        PickingViolation::LineRepeated("PEAR-CONF".to_owned())
                    ])),
                    "duplicate PEAR-CONF refused"
                );
                Ok(())
            });
            r.row(4, "| `PEAR-CONF: 540 g`, `APPL-GALA: 0 g`, `OIL-OLIV-1L: 1 piece` | refused (extra product code distinct from shipment lines) |", || {
                let s = two_line_weighed_shipment();
                ensure!(
                    shipment::pick(
                        Some(&s),
                        &[
                            PickLineInput {
                                product_code: "PEAR-CONF".to_owned(),
                                picked_quantity: Quantity::Grams(540),
                            },
                            PickLineInput {
                                product_code: "APPL-GALA".to_owned(),
                                picked_quantity: Quantity::Grams(0),
                            },
                            PickLineInput {
                                product_code: "OIL-OLIV-1L".to_owned(),
                                picked_quantity: Quantity::Pieces(1),
                            },
                        ],
                        ts("2026-03-04T07:40:00Z"),
                    ) == Err(PickRefusal::PickingResultInvalid(vec![
                        PickingViolation::LineNotOnShipment("OIL-OLIV-1L".to_owned())
                    ])),
                    "extra OIL-OLIV-1L refused"
                );
                Ok(())
            });
        }),
        // BR-SHP-007: 2 rows
        rule("BR-SHP-007", |r| {
            r.row(
                1,
                "| `540 g`, `0 g`, `2 pieces` | `picked` | `Shipment Picked` |",
                || {
                    let s = three_line_shipment();
                    let (picked, evt) = shipment::pick(
                        Some(&s),
                        &[
                            PickLineInput {
                                product_code: "PEAR-CONF".to_owned(),
                                picked_quantity: Quantity::Grams(540),
                            },
                            PickLineInput {
                                product_code: "APPL-GALA".to_owned(),
                                picked_quantity: Quantity::Grams(0),
                            },
                            PickLineInput {
                                product_code: "OIL-OLIV-1L".to_owned(),
                                picked_quantity: Quantity::Pieces(2),
                            },
                        ],
                        ts("2026-03-04T07:40:00Z"),
                    )
                    .map_err(|e| format!("{e:?}"))?;
                    ensure!(
                        matches!(picked.stage, ShipmentStage::Picked { .. })
                            && matches!(evt, Some(ShippingEvent::ShipmentPicked { .. })),
                        "partial non-zero pick -> Picked + ShipmentPicked"
                    );
                    Ok(())
                },
            );
            r.row(
                2,
                "| `0 g`, `0 g`, `0 pieces` | `unfulfillable` | `Shipment Unfulfillable` |",
                || {
                    let s = three_line_shipment();
                    let (unf, evt) = shipment::pick(
                        Some(&s),
                        &[
                            PickLineInput {
                                product_code: "PEAR-CONF".to_owned(),
                                picked_quantity: Quantity::Grams(0),
                            },
                            PickLineInput {
                                product_code: "APPL-GALA".to_owned(),
                                picked_quantity: Quantity::Grams(0),
                            },
                            PickLineInput {
                                product_code: "OIL-OLIV-1L".to_owned(),
                                picked_quantity: Quantity::Pieces(0),
                            },
                        ],
                        ts("2026-03-04T07:40:00Z"),
                    )
                    .map_err(|e| format!("{e:?}"))?;
                    ensure!(
                        matches!(unf.stage, ShipmentStage::Unfulfillable { .. })
                            && matches!(evt, Some(ShippingEvent::ShipmentUnfulfillable { .. })),
                        "all-zero pick -> Unfulfillable + ShipmentUnfulfillable"
                    );
                    Ok(())
                },
            );
        }),
        // BR-SHP-008: 4 rows
        rule("BR-SHP-008", |r| {
            r.row(1, "| `picked` | Carrier `C-1`, `TRACK-22`, handover `08:30` | allowed (transitions to `dispatched`) |", || {
                let p = picked_shipment();
                let (disp, evt) = shipment::dispatch(
                    Some(&p),
                    "C-1",
                    "TRACK-22",
                    ts("2026-03-04T08:30:00Z"),
                    false,
                    ts("2026-03-04T08:30:00Z"),
                )
                .map_err(|e| format!("{e:?}"))?;
                ensure!(
                    matches!(disp.stage, ShipmentStage::Dispatched { .. })
                        && matches!(evt, Some(ShippingEvent::ShipmentDispatched { .. })),
                    "picked -> Dispatched allowed"
                );
                Ok(())
            });
            r.row(2, "| `awaiting picking` | Carrier `C-1`, `TRACK-22`, handover `08:30` | refused (stage is `awaiting picking`) |", || {
                let aw = three_line_shipment();
                ensure!(
                    matches!(
                        shipment::dispatch(
                            Some(&aw),
                            "C-1",
                            "TRACK-22",
                            ts("2026-03-04T08:30:00Z"),
                            false,
                            ts("2026-03-04T08:30:00Z"),
                        ),
                        Err(DispatchError {
                            refusal: DispatchRefusal::ShipmentNotPicked("awaiting-picking"),
                            ..
                        })
                    ),
                    "awaiting-picking refused"
                );
                Ok(())
            });
            r.row(3, "| `cancelled` | Carrier `C-1`, `TRACK-22`, handover `08:30` | refused (stage is `cancelled`) |", || {
                let (can, _) =
                    shipment::cancel_shipment(&picked_shipment(), ts("2026-03-04T08:00:00Z"));
                ensure!(
                    matches!(
                        shipment::dispatch(
                            Some(&can),
                            "C-1",
                            "TRACK-22",
                            ts("2026-03-04T08:30:00Z"),
                            false,
                            ts("2026-03-04T08:30:00Z"),
                        ),
                        Err(DispatchError {
                            refusal: DispatchRefusal::ShipmentCancelled,
                            ..
                        })
                    ),
                    "cancelled refused"
                );
                Ok(())
            });
            r.row(4, "| `unfulfillable` | Carrier `C-1`, `TRACK-22`, handover `08:30` | refused (stage is `unfulfillable`) |", || {
                let s = three_line_shipment();
                let (unf, _) = shipment::pick(
                    Some(&s),
                    &[
                        PickLineInput {
                            product_code: "PEAR-CONF".to_owned(),
                            picked_quantity: Quantity::Grams(0),
                        },
                        PickLineInput {
                            product_code: "APPL-GALA".to_owned(),
                            picked_quantity: Quantity::Grams(0),
                        },
                        PickLineInput {
                            product_code: "OIL-OLIV-1L".to_owned(),
                            picked_quantity: Quantity::Pieces(0),
                        },
                    ],
                    ts("2026-03-04T07:40:00Z"),
                )
                .map_err(|e| format!("{e:?}"))?;
                ensure!(
                    matches!(
                        shipment::dispatch(
                            Some(&unf),
                            "C-1",
                            "TRACK-22",
                            ts("2026-03-04T08:30:00Z"),
                            false,
                            ts("2026-03-04T08:30:00Z"),
                        ),
                        Err(DispatchError {
                            refusal: DispatchRefusal::ShipmentNotPicked("unfulfillable"),
                            ..
                        })
                    ),
                    "unfulfillable refused"
                );
                Ok(())
            });
        }),
        // BR-SHP-009: 11 rows
        rule("BR-SHP-009", |r| {
            r.row(1, r#"| `"TRACK-22"` (`8` code points) | allowed |"#, || {
                ensure!(
                    shipment::is_valid_tracking_number("TRACK-22"),
                    "TRACK-22 valid"
                );
                Ok(())
            });
            r.row(2, r#"| `"A"` (`1` code point) | allowed |"#, || {
                ensure!(
                    shipment::is_valid_tracking_number("A"),
                    "single code point valid"
                );
                Ok(())
            });
            r.row(
                3,
                r#"| `62` ASCII `'A'` + `"e\u{0301}"` (`64` Unicode code points, `63` graphemes) | allowed |"#,
                || {
                    let s = format!("{}e\u{0301}", "A".repeat(62));
                    ensure!(
                        s.chars().count() == 64 && shipment::is_valid_tracking_number(&s),
                        "64 Unicode code points (63 graphemes) allowed"
                    );
                    Ok(())
                },
            );
            r.row(
                4,
                r#"| `63` ASCII `'A'` + `"e\u{0301}"` (`65` Unicode code points, `64` graphemes) | refused (length exceeds `64` code points) |"#,
                || {
                    let s = format!("{}e\u{0301}", "A".repeat(63));
                    ensure!(
                        s.chars().count() == 65 && !shipment::is_valid_tracking_number(&s),
                        "65 Unicode code points (64 graphemes) refused"
                    );
                    Ok(())
                },
            );
            r.row(
                5,
                r#"| `""` (`0` code points) | refused (length below `1` code point) |"#,
                || {
                    ensure!(!shipment::is_valid_tracking_number(""), "empty refused");
                    Ok(())
                },
            );
            r.row(
                6,
                r#"| `" TRACK-22"` (leading `U+0020`) | refused (non-visible leading character) |"#,
                || {
                    ensure!(
                        !shipment::is_valid_tracking_number(" TRACK-22"),
                        "leading U+0020 refused"
                    );
                    Ok(())
                },
            );
            r.row(
                7,
                r#"| `"TRACK-22 "` (trailing `U+0020`) | refused (non-visible trailing character) |"#,
                || {
                    ensure!(
                        !shipment::is_valid_tracking_number("TRACK-22 "),
                        "trailing U+0020 refused"
                    );
                    Ok(())
                },
            );
            r.row(
                8,
                r#"| `"\u{00A0}TRACK-22\u{00A0}"` (leading and trailing Unicode `White_Space` `U+00A0`) | refused (non-visible boundary character) |"#,
                || {
                    ensure!(
                        !shipment::is_valid_tracking_number("\u{00A0}TRACK-22\u{00A0}"),
                        "leading/trailing Unicode White_Space U+00A0 refused"
                    );
                    Ok(())
                },
            );
            r.row(
                9,
                r#"| `"TRACK\n22"` (contains C0 control `U+000A`) | refused (control character) |"#,
                || {
                    ensure!(
                        !shipment::is_valid_tracking_number("TRACK\n22"),
                        "C0 control U+000A refused"
                    );
                    Ok(())
                },
            );
            r.row(
                10,
                r#"| `"TRACK\u{007F}22"` (contains DEL control `U+007F`) | refused (control character) |"#,
                || {
                    ensure!(
                        !shipment::is_valid_tracking_number("TRACK\u{007F}22"),
                        "DEL control U+007F refused"
                    );
                    Ok(())
                },
            );
            r.row(
                11,
                r#"| `"TRACK\u{0085}22"` (contains C1 control `U+0085`) | refused (control character) |"#,
                || {
                    ensure!(
                        !shipment::is_valid_tracking_number("TRACK\u{0085}22"),
                        "C1 control U+0085 refused"
                    );
                    Ok(())
                },
            );
        }),
        // BR-SHP-010: 5 rows
        rule("BR-SHP-010", |r| {
            r.row(1, "| `O-1001`, `C-1`, `TRACK-22`, handover `08:30` | `O-1001`, `C-1`, `TRACK-22`, handover `08:30` | original acceptance returned ([BR-GEN-001](br-gen-001-repeated-requests.md)) |", || {
                let disp = dispatched_shipment("2026-03-04T08:30:00Z");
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
                    "identical repeat returns original acceptance"
                );
                Ok(())
            });
            r.row(2, "| `O-1001`, `C-1`, `TRACK-22`, handover `08:30` | `O-1001`, `C-1`, `TRACK-23`, handover `08:30` | refused (tracking number conflict) |", || {
                let disp = dispatched_shipment("2026-03-04T08:30:00Z");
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
                    "different tracking number -> DispatchConflict"
                );
                Ok(())
            });
            r.row(3, "| `O-1001`, `C-1`, `TRACK-22`, handover `08:30` | `O-1001`, `C-2`, `TRACK-22`, handover `08:30` | refused (carrier conflict) |", || {
                let disp = dispatched_shipment("2026-03-04T08:30:00Z");
                ensure!(
                    matches!(
                        shipment::dispatch(
                            Some(&disp),
                            "C-2",
                            "TRACK-22",
                            ts("2026-03-04T08:30:00Z"),
                            false,
                            ts("2026-03-04T08:35:00Z"),
                        ),
                        Err(DispatchError {
                            refusal: DispatchRefusal::DispatchConflict,
                            ..
                        })
                    ),
                    "different carrier -> DispatchConflict"
                );
                Ok(())
            });
            r.row(4, "| `O-1001`, `C-1`, `TRACK-22`, handover `08:30` | `O-1001`, `C-1`, `TRACK-22`, handover `08:45` | refused (handover timestamp conflict) |", || {
                let disp = dispatched_shipment("2026-03-04T08:30:00Z");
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
                    "different handover timestamp -> DispatchConflict"
                );
                Ok(())
            });
            r.row(5, "| `O-1001`, `C-1`, `TRACK-22`, handover `08:30` | `O-1002`, `C-1`, `TRACK-22`, handover `08:30` | refused (tracking number assigned to another shipment) |", || {
                let p2 = picked_shipment();
                ensure!(
                    matches!(
                        shipment::dispatch(
                            Some(&p2),
                            "C-1",
                            "TRACK-22",
                            ts("2026-03-04T08:30:00Z"),
                            true,
                            ts("2026-03-04T08:30:00Z"),
                        ),
                        Err(DispatchError {
                            refusal: DispatchRefusal::TrackingNumberTaken,
                            ..
                        })
                    ),
                    "tracking number already bound to another shipment -> TrackingNumberTaken"
                );
                Ok(())
            });
        }),
        // BR-SHP-011: 4 rows
        rule("BR-SHP-011", |r| {
            r.row(1, "| `dispatched` by `C-1` (`handover 08:30`) | `C-1`: `delivered` at `11:20` (received `11:20`) | allowed (transitions to `delivered`) |", || {
                let disp = dispatched_shipment("2026-03-04T08:30:00Z");
                let (del, evt) = shipment::report_delivery_outcome(
                    Some(&disp),
                    "C-1",
                    DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
                    ts("2026-03-04T11:20:00Z"),
                )
                .map_err(|e| format!("{e:?}"))?;
                ensure!(
                    matches!(del.stage, ShipmentStage::Delivered { .. })
                        && matches!(evt, Some(ShippingEvent::ShipmentDelivered { .. })),
                    "dispatched -> delivered allowed"
                );
                Ok(())
            });
            r.row(2, "| `delivered` (`11:20`) by `C-1` | `C-1`: `delivered` at `11:20` (received `11:25`) | original acceptance returned |", || {
                let disp = dispatched_shipment("2026-03-04T08:30:00Z");
                let (del, _) = shipment::report_delivery_outcome(
                    Some(&disp),
                    "C-1",
                    DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
                    ts("2026-03-04T11:20:00Z"),
                )
                .map_err(|e| format!("{e:?}"))?;
                let (same, evt) = shipment::report_delivery_outcome(
                    Some(&del),
                    "C-1",
                    DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
                    ts("2026-03-04T11:25:00Z"),
                )
                .map_err(|e| format!("{e:?}"))?;
                ensure!(
                    same == del && evt.is_none(),
                    "identical delivered report returns original acceptance"
                );
                Ok(())
            });
            r.row(3, "| `delivered` (`11:20`) by `C-1` | `C-1`: `failed` (`parcel lost`, received `11:25`) | refused (outcome conflict) |", || {
                let disp = dispatched_shipment("2026-03-04T08:30:00Z");
                let (del, _) = shipment::report_delivery_outcome(
                    Some(&disp),
                    "C-1",
                    DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
                    ts("2026-03-04T11:20:00Z"),
                )
                .map_err(|e| format!("{e:?}"))?;
                ensure!(
                    shipment::report_delivery_outcome(
                        Some(&del),
                        "C-1",
                        DeliveryOutcomeInput::Failed(FailureReason::ParcelLost),
                        ts("2026-03-04T11:25:00Z"),
                    ) == Err(DeliveryOutcomeRefusal::DeliveryOutcomeConflict),
                    "conflicting outcome after delivered -> DeliveryOutcomeConflict"
                );
                Ok(())
            });
            r.row(4, "| `picked` | `C-1`: `delivered` at `11:20` (received `11:20`) | refused (stage is `picked`) |", || {
                let p = picked_shipment();
                ensure!(
                    shipment::report_delivery_outcome(
                        Some(&p),
                        "C-1",
                        DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
                        ts("2026-03-04T11:20:00Z"),
                    ) == Err(DeliveryOutcomeRefusal::ShipmentNotDispatched("picked")),
                    "delivery outcome on picked stage -> ShipmentNotDispatched"
                );
                Ok(())
            });
        }),
        // BR-SHP-012: 4 rows
        rule("BR-SHP-012", |r| {
            r.row(1, "| `awaiting picking` | `cancelled` | Refused ([BR-SHP-008](br-shp-008-dispatch-of-picked-shipments.md)) |", || {
                let (can, esc) =
                    shipment::cancel_shipment(&three_line_shipment(), ts("2026-03-03T19:00:00Z"));
                ensure!(
                    matches!(can.stage, ShipmentStage::Cancelled { .. }) && esc.is_none(),
                    "awaiting picking -> cancelled"
                );
                ensure!(
                    matches!(
                        shipment::dispatch(
                            Some(&can),
                            "C-1",
                            "TRACK-22",
                            ts("2026-03-04T08:30:00Z"),
                            false,
                            ts("2026-03-04T08:30:00Z"),
                        ),
                        Err(DispatchError {
                            refusal: DispatchRefusal::ShipmentCancelled,
                            ..
                        })
                    ),
                    "cancelled shipment cannot be dispatched"
                );
                Ok(())
            });
            r.row(2, "| `picked` | `cancelled` | Refused ([BR-SHP-008](br-shp-008-dispatch-of-picked-shipments.md)) |", || {
                let (can, esc) =
                    shipment::cancel_shipment(&picked_shipment(), ts("2026-03-04T08:00:00Z"));
                ensure!(
                    matches!(can.stage, ShipmentStage::Cancelled { .. }) && esc.is_none(),
                    "picked -> cancelled"
                );
                ensure!(
                    matches!(
                        shipment::dispatch(
                            Some(&can),
                            "C-1",
                            "TRACK-22",
                            ts("2026-03-04T08:30:00Z"),
                            false,
                            ts("2026-03-04T08:30:00Z"),
                        ),
                        Err(DispatchError {
                            refusal: DispatchRefusal::ShipmentCancelled,
                            ..
                        })
                    ),
                    "cancelled (was picked) shipment refuses dispatch"
                );
                Ok(())
            });
            r.row(
                3,
                "| `unfulfillable`, `cancelled` | Preserved | Refused |",
                || {
                    let (unf, _) = shipment::pick(
                        Some(&three_line_shipment()),
                        &[
                            PickLineInput {
                                product_code: "PEAR-CONF".to_owned(),
                                picked_quantity: Quantity::Grams(0),
                            },
                            PickLineInput {
                                product_code: "APPL-GALA".to_owned(),
                                picked_quantity: Quantity::Grams(0),
                            },
                            PickLineInput {
                                product_code: "OIL-OLIV-1L".to_owned(),
                                picked_quantity: Quantity::Pieces(0),
                            },
                        ],
                        ts("2026-03-04T07:40:00Z"),
                    )
                    .map_err(|e| format!("{e:?}"))?;
                    let (can, _) = shipment::cancel_shipment(
                        &three_line_shipment(),
                        ts("2026-03-03T19:00:00Z"),
                    );
                    for term in [unf, can] {
                        let (preserved, esc) =
                            shipment::cancel_shipment(&term, ts("2026-03-04T08:00:00Z"));
                        ensure!(
                            preserved == term && esc.is_none(),
                            "unfulfillable / cancelled preserved on cancel"
                        );
                    }
                    Ok(())
                },
            );
            r.row(4, "| `dispatched`, `delivered`, `delivery failed` | Preserved (escalated operationally) | Already dispatched |", || {
                let disp = dispatched_shipment("2026-03-04T08:30:00Z");
                let (del, _) = shipment::report_delivery_outcome(
                    Some(&disp),
                    "C-1",
                    DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
                    ts("2026-03-04T11:20:00Z"),
                )
                .map_err(|e| format!("{e:?}"))?;
                let (fail, _) = shipment::report_delivery_outcome(
                    Some(&disp),
                    "C-1",
                    DeliveryOutcomeInput::Failed(FailureReason::ParcelLost),
                    ts("2026-03-04T11:20:00Z"),
                )
                .map_err(|e| format!("{e:?}"))?;
                for post in [disp, del, fail] {
                    let (preserved, esc) =
                        shipment::cancel_shipment(&post, ts("2026-03-04T12:00:00Z"));
                    ensure!(
                        preserved == post
                            && esc
                                .is_some_and(|e| e.kind == EscalationKind::CancelledAfterHandover),
                        "post-handover cancel preserves stage and escalates"
                    );
                }
                Ok(())
            });
        }),
        // BR-SHP-013: 5 rows
        rule("BR-SHP-013", |r| {
            r.row(1, "| Wednesday `08:30` | Wednesday `08:30` | Wednesday `08:30` | allowed (exact lower boundary: `08:30 <= 08:30 <= 08:30`) |", || {
                let disp = dispatched_shipment("2026-03-04T08:30:00Z");
                ensure!(
                    shipment::report_delivery_outcome(
                        Some(&disp),
                        "C-1",
                        DeliveryOutcomeInput::Delivered(ts("2026-03-04T08:30:00Z")),
                        ts("2026-03-04T08:30:00Z"),
                    )
                    .is_ok(),
                    "exact lower boundary 08:30 <= 08:30 <= 08:30 allowed"
                );
                Ok(())
            });
            r.row(
                2,
                "| Wednesday `08:30` | Wednesday `11:20` | Wednesday `11:20` | allowed |",
                || {
                    let disp = dispatched_shipment("2026-03-04T08:30:00Z");
                    ensure!(
                        shipment::report_delivery_outcome(
                            Some(&disp),
                            "C-1",
                            DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
                            ts("2026-03-04T11:20:00Z"),
                        )
                        .is_ok(),
                        "08:30 <= 11:20 <= 11:20 allowed"
                    );
                    Ok(())
                },
            );
            r.row(3, "| Wednesday `12:00` (delayed carrier confirmation) | Wednesday `12:05` | Wednesday `11:20` | allowed (`08:30 <= 11:20 <= 12:05`) |", || {
                let disp = dispatched_shipment("2026-03-04T12:00:00Z");
                ensure!(
                    shipment::report_delivery_outcome(
                        Some(&disp),
                        "C-1",
                        DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
                        ts("2026-03-04T12:05:00Z"),
                    )
                    .is_ok(),
                    "delayed carrier confirmation 08:30 <= 11:20 <= 12:05 allowed"
                );
                Ok(())
            });
            r.row(4, "| Wednesday `08:30` | Wednesday `11:20` | Wednesday `08:29` | refused (earlier than `handover timestamp`) |", || {
                let disp = dispatched_shipment("2026-03-04T08:30:00Z");
                ensure!(
                    matches!(
                        shipment::report_delivery_outcome(
                            Some(&disp),
                            "C-1",
                            DeliveryOutcomeInput::Delivered(ts("2026-03-04T08:29:00Z")),
                            ts("2026-03-04T11:20:00Z"),
                        ),
                        Err(DeliveryOutcomeRefusal::DeliveryTimestampOutOfBounds { .. })
                    ),
                    "08:29 < handover 08:30 refused"
                );
                Ok(())
            });
            r.row(5, "| Wednesday `08:30` | Wednesday `11:20` | Wednesday `11:25` | refused (later than current Shop time) |", || {
                let disp = dispatched_shipment("2026-03-04T08:30:00Z");
                ensure!(
                    matches!(
                        shipment::report_delivery_outcome(
                            Some(&disp),
                            "C-1",
                            DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:25:00Z")),
                            ts("2026-03-04T11:20:00Z"),
                        ),
                        Err(DeliveryOutcomeRefusal::DeliveryTimestampOutOfBounds { .. })
                    ),
                    "11:25 > now 11:20 refused"
                );
                Ok(())
            });
        }),
        // BR-SHP-014: 2 rows
        rule("BR-SHP-014", |r| {
            r.row(1, "| `C-1` | `C-1` | allowed |", || {
                let disp = dispatched_shipment("2026-03-04T08:30:00Z");
                ensure!(
                    shipment::report_delivery_outcome(
                        Some(&disp),
                        "C-1",
                        DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
                        ts("2026-03-04T11:20:00Z"),
                    )
                    .is_ok(),
                    "dispatching carrier C-1 allowed"
                );
                Ok(())
            });
            r.row(
                2,
                "| `C-1` | `C-2` | refused (reporting carrier differs from dispatching carrier) |",
                || {
                    let disp = dispatched_shipment("2026-03-04T08:30:00Z");
                    ensure!(
                        shipment::report_delivery_outcome(
                            Some(&disp),
                            "C-2",
                            DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
                            ts("2026-03-04T11:20:00Z"),
                        ) == Err(DeliveryOutcomeRefusal::NotTheDispatchingCarrier),
                        "other carrier C-2 refused"
                    );
                    Ok(())
                },
            );
        }),
        // BR-SHP-015: 5 rows
        rule("BR-SHP-015", |r| {
            r.row(1, "| Wednesday `07:40` | Wednesday `07:40` | allowed (exact lower boundary: `07:40 <= 07:40 <= 07:40`) |", || {
                let p = picked_shipment();
                ensure!(
                    shipment::dispatch(
                        Some(&p),
                        "C-1",
                        "TRACK-22",
                        ts("2026-03-04T07:40:00Z"),
                        false,
                        ts("2026-03-04T07:40:00Z"),
                    )
                    .is_ok(),
                    "exact lower boundary 07:40 <= 07:40 <= 07:40 allowed"
                );
                Ok(())
            });
            r.row(
                2,
                "| Wednesday `08:30` | Wednesday `08:30` | allowed |",
                || {
                    let p = picked_shipment();
                    ensure!(
                        shipment::dispatch(
                            Some(&p),
                            "C-1",
                            "TRACK-22",
                            ts("2026-03-04T08:30:00Z"),
                            false,
                            ts("2026-03-04T08:30:00Z"),
                        )
                        .is_ok(),
                        "07:40 <= 08:30 <= 08:30 allowed"
                    );
                    Ok(())
                },
            );
            r.row(3, "| Wednesday `12:00` (delayed carrier confirmation) | Wednesday `08:30` | allowed (`07:40 <= 08:30 <= 12:00`) |", || {
                let p = picked_shipment();
                ensure!(
                    shipment::dispatch(
                        Some(&p),
                        "C-1",
                        "TRACK-22",
                        ts("2026-03-04T08:30:00Z"),
                        false,
                        ts("2026-03-04T12:00:00Z"),
                    )
                    .is_ok(),
                    "delayed confirmation 07:40 <= 08:30 <= 12:00 allowed"
                );
                Ok(())
            });
            r.row(4, "| Wednesday `08:30` | Wednesday `07:39` | refused (earlier than `picking timestamp`) |", || {
                let p = picked_shipment();
                ensure!(
                    matches!(
                        shipment::dispatch(
                            Some(&p),
                            "C-1",
                            "TRACK-22",
                            ts("2026-03-04T07:39:00Z"),
                            false,
                            ts("2026-03-04T08:30:00Z"),
                        ),
                        Err(DispatchError {
                            refusal: DispatchRefusal::HandoverTimestampOutOfBounds { .. },
                            ..
                        })
                    ),
                    "07:39 < picked 07:40 refused"
                );
                Ok(())
            });
            r.row(5, "| Wednesday `08:30` | Wednesday `08:35` | refused (later than current Shop time) |", || {
                let p = picked_shipment();
                ensure!(
                    matches!(
                        shipment::dispatch(
                            Some(&p),
                            "C-1",
                            "TRACK-22",
                            ts("2026-03-04T08:35:00Z"),
                            false,
                            ts("2026-03-04T08:30:00Z"),
                        ),
                        Err(DispatchError {
                            refusal: DispatchRefusal::HandoverTimestampOutOfBounds { .. },
                            ..
                        })
                    ),
                    "08:35 > now 08:30 refused"
                );
                Ok(())
            });
        }),
        // BR-SHP-016: 10 rows
        rule("BR-SHP-016", |r| {
            let mk_s = |stage: ShipmentStage| {
                let mut s = three_line_shipment();
                s.stage = stage;
                s
            };
            let t = ts("2026-04-11T19:00:00Z");
            r.row(
                1,
                "| `awaiting picking` | `none` | `CARR-1` | excluded |",
                || {
                    ensure!(
                        !is_carrier_visible(&mk_s(ShipmentStage::AwaitingPicking), "CARR-1"),
                        "awaiting picking excluded"
                    );
                    Ok(())
                },
            );
            r.row(2, "| `picked` | `none` | `CARR-1` | included |", || {
                ensure!(
                    is_carrier_visible(&mk_s(ShipmentStage::Picked { picked_at: t }), "CARR-1"),
                    "picked included"
                );
                Ok(())
            });
            r.row(
                3,
                "| `unfulfillable` | `none` | `CARR-1` | excluded |",
                || {
                    ensure!(
                        !is_carrier_visible(
                            &mk_s(ShipmentStage::Unfulfillable { picked_at: t }),
                            "CARR-1"
                        ),
                        "unfulfillable excluded"
                    );
                    Ok(())
                },
            );
            r.row(4, "| `cancelled` | `none` | `CARR-1` | excluded |", || {
                ensure!(
                    !is_carrier_visible(
                        &mk_s(ShipmentStage::Cancelled {
                            cancelled_at: t,
                            prior_picked_at: None,
                        }),
                        "CARR-1"
                    ),
                    "cancelled excluded"
                );
                Ok(())
            });
            r.row(
                5,
                "| `dispatched` | `CARR-1` | `CARR-1` | included |",
                || {
                    ensure!(
                        is_carrier_visible(
                            &mk_s(ShipmentStage::Dispatched {
                                picked_at: t,
                                carrier_id: "CARR-1".to_owned(),
                                tracking_number: "TRK-1".to_owned(),
                                handed_over_at: t,
                                dispatch_recorded_at: t,
                            }),
                            "CARR-1"
                        ),
                        "dispatched by CARR-1 included"
                    );
                    Ok(())
                },
            );
            r.row(
                6,
                "| `dispatched` | `CARR-2` | `CARR-1` | excluded |",
                || {
                    ensure!(
                        !is_carrier_visible(
                            &mk_s(ShipmentStage::Dispatched {
                                picked_at: t,
                                carrier_id: "CARR-2".to_owned(),
                                tracking_number: "TRK-2".to_owned(),
                                handed_over_at: t,
                                dispatch_recorded_at: t,
                            }),
                            "CARR-1"
                        ),
                        "dispatched by CARR-2 excluded"
                    );
                    Ok(())
                },
            );
            r.row(
                7,
                "| `delivered` | `CARR-1` | `CARR-1` | included |",
                || {
                    ensure!(
                        is_carrier_visible(
                            &mk_s(ShipmentStage::Delivered {
                                picked_at: t,
                                carrier_id: "CARR-1".to_owned(),
                                tracking_number: "TRK-1".to_owned(),
                                handed_over_at: t,
                                dispatch_recorded_at: t,
                                delivered_at: t,
                            }),
                            "CARR-1"
                        ),
                        "delivered by CARR-1 included"
                    );
                    Ok(())
                },
            );
            r.row(
                8,
                "| `delivered` | `CARR-2` | `CARR-1` | excluded |",
                || {
                    ensure!(
                        !is_carrier_visible(
                            &mk_s(ShipmentStage::Delivered {
                                picked_at: t,
                                carrier_id: "CARR-2".to_owned(),
                                tracking_number: "TRK-2".to_owned(),
                                handed_over_at: t,
                                dispatch_recorded_at: t,
                                delivered_at: t,
                            }),
                            "CARR-1"
                        ),
                        "delivered by CARR-2 excluded"
                    );
                    Ok(())
                },
            );
            r.row(
                9,
                "| `delivery failed` | `CARR-1` | `CARR-1` | included |",
                || {
                    ensure!(
                        is_carrier_visible(
                            &mk_s(ShipmentStage::DeliveryFailed {
                                picked_at: t,
                                carrier_id: "CARR-1".to_owned(),
                                tracking_number: "TRK-1".to_owned(),
                                handed_over_at: t,
                                dispatch_recorded_at: t,
                                failure_reason: FailureReason::RecipientAbsent,
                            }),
                            "CARR-1"
                        ),
                        "delivery failed by CARR-1 included"
                    );
                    Ok(())
                },
            );
            r.row(
                10,
                "| `delivery failed` | `CARR-2` | `CARR-1` | excluded |",
                || {
                    ensure!(
                        !is_carrier_visible(
                            &mk_s(ShipmentStage::DeliveryFailed {
                                picked_at: t,
                                carrier_id: "CARR-2".to_owned(),
                                tracking_number: "TRK-2".to_owned(),
                                handed_over_at: t,
                                dispatch_recorded_at: t,
                                failure_reason: FailureReason::RecipientAbsent,
                            }),
                            "CARR-1"
                        ),
                        "delivery failed by CARR-2 excluded"
                    );
                    Ok(())
                },
            );
        }),
        // BR-SHP-017: 8 rows
        rule("BR-SHP-017", |r| {
            let mk_ship =
                |num: &str, dd: chrono::NaiveDate, postcode: &str, stage: ShipmentStage| {
                    let mut s = three_line_shipment();
                    s.order_number = num.to_owned();
                    s.delivery_date = dd;
                    s.order_cut_off = ts("2026-04-11T19:00:00Z");
                    s.delivery_address.postcode = postcode.to_owned();
                    s.stage = stage;
                    s
                };
            let t_early = ts("2026-04-11T18:00:00Z");
            let t = ts("2026-04-11T19:00:00Z");
            r.row(
                1,
                "| `O-1009` (`2026-04-12`), `O-1003` (`2026-04-12`), `O-1001` (`2026-04-13`) | sort omitted (default ascending delivery date) | `[O-1003, O-1009, O-1001]` (same-day tie broken by ascending cut-off and ascending lexicographical order number) | allowed |",
                || {
                    let ships = vec![
                        mk_ship("O-1009", d("2026-04-12"), "SW1A 1AA", ShipmentStage::Picked { picked_at: t }),
                        mk_ship("O-1003", d("2026-04-12"), "SW1A 1AA", ShipmentStage::Picked { picked_at: t }),
                        mk_ship("O-1001", d("2026-04-13"), "SW1A 1AA", ShipmentStage::Picked { picked_at: t }),
                    ];
                    let q = CarrierShipmentsQuery::validate("CARR-1", None, None, None, None, None, None)
                        .map_err(|e| format!("{e:?}"))?;
                    let res = list_carrier_shipments(&ships, &q);
                    let nums: Vec<&str> = res.items.iter().map(|s| s.order_number.as_str()).collect();
                    ensure!(nums == ["O-1003", "O-1009", "O-1001"], "default delivery_date_asc");

                    // Also exercise distinct same-day `order_cut_off` tie-breaking precedence over `order_number`.
                    let mut o1009_early =
                        mk_ship("O-1009", d("2026-04-12"), "SW1A 1AA", ShipmentStage::Picked { picked_at: t });
                    o1009_early.order_cut_off = t_early;
                    let ships_cutoff = vec![
                        mk_ship("O-1003", d("2026-04-12"), "SW1A 1AA", ShipmentStage::Picked { picked_at: t }),
                        o1009_early,
                        mk_ship("O-1001", d("2026-04-13"), "SW1A 1AA", ShipmentStage::Picked { picked_at: t }),
                    ];
                    let res_cutoff = list_carrier_shipments(&ships_cutoff, &q);
                    let nums_cutoff: Vec<&str> =
                        res_cutoff.items.iter().map(|s| s.order_number.as_str()).collect();
                    ensure!(
                        nums_cutoff == ["O-1009", "O-1003", "O-1001"],
                        "earlier same-day order_cut_off precedes lexicographical order_number"
                    );
                    Ok(())
                },
            );
            r.row(
                2,
                "| `O-1009` (`2026-04-12`), `O-1003` (`2026-04-12`), `O-1001` (`2026-04-13`) | sort ascending lexicographical order number | `[O-1001, O-1003, O-1009]` | allowed |",
                || {
                    let ships = vec![
                        mk_ship("O-1009", d("2026-04-12"), "SW1A 1AA", ShipmentStage::Picked { picked_at: t }),
                        mk_ship("O-1003", d("2026-04-12"), "SW1A 1AA", ShipmentStage::Picked { picked_at: t }),
                        mk_ship("O-1001", d("2026-04-13"), "SW1A 1AA", ShipmentStage::Picked { picked_at: t }),
                    ];
                    let q = CarrierShipmentsQuery::validate(
                        "CARR-1",
                        None,
                        None,
                        None,
                        Some("order_number_asc"),
                        None,
                        None,
                    )
                    .map_err(|e| format!("{e:?}"))?;
                    let res = list_carrier_shipments(&ships, &q);
                    let nums: Vec<&str> = res.items.iter().map(|s| s.order_number.as_str()).collect();
                    ensure!(nums == ["O-1001", "O-1003", "O-1009"], "order_number_asc");
                    Ok(())
                },
            );
            r.row(
                3,
                "| `O-1003` (`dispatched`, postcode `\"SW1A 1AA\"`, tracking `\"TRK-100\"`), `O-1009` (`picked`, postcode `\"EC1A 1BB\"`, tracking `none`) | search `\"trk-100\"` | `[O-1003]` (case-insensitive tracking number match) | allowed |",
                || {
                    let ships = vec![
                        mk_ship(
                            "O-1003",
                            d("2026-04-12"),
                            "SW1A 1AA",
                            ShipmentStage::Dispatched {
                                picked_at: t,
                                carrier_id: "CARR-1".to_owned(),
                                tracking_number: "TRK-100".to_owned(),
                                handed_over_at: t,
                                dispatch_recorded_at: t,
                            },
                        ),
                        mk_ship("O-1009", d("2026-04-12"), "EC1A 1BB", ShipmentStage::Picked { picked_at: t }),
                    ];
                    let q = CarrierShipmentsQuery::validate(
                        "CARR-1",
                        Some("trk-100"),
                        None,
                        None,
                        None,
                        None,
                        None,
                    )
                    .map_err(|e| format!("{e:?}"))?;
                    let res = list_carrier_shipments(&ships, &q);
                    let nums: Vec<&str> = res.items.iter().map(|s| s.order_number.as_str()).collect();
                    ensure!(nums == ["O-1003"], "tracking number search");
                    Ok(())
                },
            );
            r.row(
                4,
                "| `O-1003` (`dispatched`, postcode `\"SW1A 1AA\"`, tracking `\"TRK-100\"`), `O-1009` (`picked`, postcode `\"EC1A 1BB\"`, tracking `none`) | search `\"ec1a\"` | `[O-1009]` (case-insensitive postcode match) | allowed |",
                || {
                    let ships = vec![
                        mk_ship(
                            "O-1003",
                            d("2026-04-12"),
                            "SW1A 1AA",
                            ShipmentStage::Dispatched {
                                picked_at: t,
                                carrier_id: "CARR-1".to_owned(),
                                tracking_number: "TRK-100".to_owned(),
                                handed_over_at: t,
                                dispatch_recorded_at: t,
                            },
                        ),
                        mk_ship("O-1009", d("2026-04-12"), "EC1A 1BB", ShipmentStage::Picked { picked_at: t }),
                    ];
                    let q = CarrierShipmentsQuery::validate(
                        "CARR-1",
                        Some("ec1a"),
                        None,
                        None,
                        None,
                        None,
                        None,
                    )
                    .map_err(|e| format!("{e:?}"))?;
                    let res = list_carrier_shipments(&ships, &q);
                    let nums: Vec<&str> = res.items.iter().map(|s| s.order_number.as_str()).collect();
                    ensure!(nums == ["O-1009"], "postcode search");
                    Ok(())
                },
            );
            r.row(
                5,
                "| `O-1003` (`dispatched`, `2026-04-12`), `O-1009` (`picked`, `2026-04-12`), `O-1010` (`picked`, `2026-04-13`) | stage `picked`, delivery date `2026-04-12` | `[O-1009]` | allowed |",
                || {
                    let ships = vec![
                        mk_ship(
                            "O-1003",
                            d("2026-04-12"),
                            "SW1A 1AA",
                            ShipmentStage::Dispatched {
                                picked_at: t,
                                carrier_id: "CARR-1".to_owned(),
                                tracking_number: "TRK-100".to_owned(),
                                handed_over_at: t,
                                dispatch_recorded_at: t,
                            },
                        ),
                        mk_ship("O-1009", d("2026-04-12"), "EC1A 1BB", ShipmentStage::Picked { picked_at: t }),
                        mk_ship("O-1010", d("2026-04-13"), "EC1A 1BB", ShipmentStage::Picked { picked_at: t }),
                    ];
                    let q = CarrierShipmentsQuery::validate(
                        "CARR-1",
                        None,
                        Some("picked"),
                        Some("2026-04-12"),
                        None,
                        None,
                        None,
                    )
                    .map_err(|e| format!("{e:?}"))?;
                    let res = list_carrier_shipments(&ships, &q);
                    let nums: Vec<&str> = res.items.iter().map(|s| s.order_number.as_str()).collect();
                    ensure!(nums == ["O-1009"], "stage + delivery_date filter");
                    Ok(())
                },
            );
            r.row(
                6,
                "| `O-1009` (`picked`, `2026-04-12`) | stage `\"awaiting picking\"` | `none` | refused (stage outside carrier-visible filter set) |",
                || {
                    let wire_stage = match "awaiting picking" {
                        "awaiting picking" => "awaiting-picking",
                        "delivery failed" => "delivery-failed",
                        other => other,
                    };
                    ensure!(
                        CarrierShipmentsQuery::validate(
                            "CARR-1",
                            None,
                            Some(wire_stage),
                            None,
                            None,
                            None,
                            None,
                        ) == Err(CarrierShipmentsRefusal::ShipmentStageUnknown),
                        "non-carrier-visible stage refused"
                    );
                    Ok(())
                },
            );
            r.row(
                7,
                "| `O-1009` (`picked`, `2026-04-12`) | delivery date `\"2026-02-30\"` | `none` | refused (invalid calendar date filter) |",
                || {
                    ensure!(
                        CarrierShipmentsQuery::validate(
                            "CARR-1",
                            None,
                            None,
                            Some("2026-02-30"),
                            None,
                            None,
                            None,
                        ) == Err(CarrierShipmentsRefusal::DeliveryDateInvalid),
                        "invalid calendar date refused"
                    );
                    Ok(())
                },
            );
            r.row(
                8,
                "| `O-1009` (`picked`, `2026-04-12`) | sort `\"latest\"` | `none` | refused (unknown carrier shipment sort order) |",
                || {
                    ensure!(
                        CarrierShipmentsQuery::validate(
                            "CARR-1",
                            None,
                            None,
                            None,
                            Some("latest"),
                            None,
                            None,
                        ) == Err(CarrierShipmentsRefusal::SortOrderUnknown),
                        "unknown sort order refused"
                    );
                    Ok(())
                },
            );
        }),
    ]
}

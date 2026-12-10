//! Deterministic OKF v0.3 rule computation executor linked directly to production Rust domain crates.
//! @implements ADR-0010, BR-GEN-001, BR-GEN-002, BR-ORD-001, BR-ORD-002, BR-ORD-003, BR-ORD-004, BR-ORD-005, BR-ORD-006, BR-ORD-007, BR-ORD-008, BR-ORD-009, BR-ORD-010, BR-ORD-011, BR-ORD-012, BR-ORD-013, BR-ORD-014, BR-ORD-015, BR-ORD-016, BR-ORD-017, BR-ORD-018, BR-ORD-019, BR-ORD-020, BR-ORD-021, BR-ORD-022, BR-ORD-023, BR-ORD-024, BR-ORD-025, BR-ORD-026, BR-BIL-001, BR-BIL-002, BR-BIL-003, BR-BIL-004, BR-BIL-005, BR-BIL-006, BR-BIL-007, BR-BIL-008, BR-SHP-001, BR-SHP-002, BR-SHP-003, BR-SHP-004, BR-SHP-005, BR-SHP-006, BR-SHP-007, BR-SHP-008, BR-SHP-009, BR-SHP-010, BR-SHP-011, BR-SHP-012, BR-SHP-013, BR-SHP-014, BR-SHP-015, BR-NTF-001, BR-NTF-002, BR-NTF-003

use std::collections::HashMap;
use std::process::ExitCode;

use billing_domain::payment::{
    self, AttemptRefusal, BillingEvent, EscalationKind as BilEsc, PaymentStage,
    ProviderInstruction, ProviderReply,
};
use chrono::{DateTime, NaiveDate, Utc};
use notifications_domain::recipient::{self, ActionWindow, LetterKind, RecipientStanding};
use ordering_domain::catalogue::{self, CatalogueRefusal};
use ordering_domain::order::{
    self, CancelRefusal, LineRefundRefusal, OrderLineInput, OrderStage, OrderingEvent,
    PlacementRefusal, PlacementViolation,
};
use ordering_domain::pricing;
use ordering_domain::types::{
    self, CancellationReason, DeliveryAddress, FailureReason, OfferStatus, PickedQuantity, Product,
    RequestedQuantity, SellingMethod,
};
use serde::Serialize;
use shipping_domain::shipment::{
    self, DeliveryAddress as ShpAddress, DeliveryOutcomeInput, DeliveryOutcomeRefusal,
    DispatchRefusal, EscalationKind as ShpEsc, FailureReason as ShpFailureReason, PickLineInput,
    PickRefusal, PickingViolation, Quantity, SellingMethod as ShpMethod, ShipmentLine,
    ShipmentStage,
};
use workflow::command;
use workflow::fingerprint::{CanonicalValue, encode_canonical, sha256_hex};

#[derive(Debug, Serialize)]
struct RuleOutcome {
    id: &'static str,
    cases: usize,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Debug, Serialize)]
struct ExecutionReport {
    context: String,
    passed: usize,
    failed: usize,
    status: &'static str,
    rules: Vec<RuleOutcome>,
}

fn ts(s: &str) -> DateTime<Utc> {
    clock::parse_rfc3339_utc(s).expect("valid static timestamp")
}

fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").expect("valid static date")
}

fn check_rule<F: FnOnce() -> Result<(), String>>(
    id: &'static str,
    cases: usize,
    f: F,
) -> RuleOutcome {
    match f() {
        Ok(()) => RuleOutcome {
            id,
            cases,
            status: "passed",
            error: None,
        },
        Err(msg) => RuleOutcome {
            id,
            cases,
            status: "failed",
            error: Some(msg),
        },
    }
}

macro_rules! ensure {
    ($cond:expr, $msg:expr) => {
        if !$cond {
            return Err($msg.to_owned());
        }
    };
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let context = if args.len() >= 3 && args[1] == "--context" {
        args[2].as_str()
    } else if args.len() == 2 && !args[1].starts_with('-') {
        args[1].as_str()
    } else {
        "all"
    };

    let rules = match context {
        "ordering" => run_ordering_rules(),
        "billing" => run_billing_rules(),
        "shipping" => run_shipping_rules(),
        "notifications" => run_notifications_rules(),
        "all" => {
            let mut all = Vec::new();
            all.extend(run_ordering_rules());
            all.extend(run_billing_rules());
            all.extend(run_shipping_rules());
            all.extend(run_notifications_rules());
            all
        }
        other => {
            eprintln!(
                "unknown context '{other}' (expected ordering|billing|shipping|notifications|all)"
            );
            return ExitCode::FAILURE;
        }
    };

    let passed = rules.iter().filter(|r| r.status == "passed").count();
    let failed = rules.len() - passed;
    let report = ExecutionReport {
        context: context.to_owned(),
        passed,
        failed,
        status: if failed == 0 { "passed" } else { "failed" },
        rules,
    };

    println!(
        "{}",
        serde_json::to_string_pretty(&report).expect("serialize execution report")
    );
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn ord_addr() -> DeliveryAddress {
    DeliveryAddress {
        recipient_name: "Ada Lovelace".to_owned(),
        street_and_number: "12 High St".to_owned(),
        city: "London".to_owned(),
        postcode: "SW1A 1AA".to_owned(),
    }
}

fn ord_cat() -> HashMap<String, Product> {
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
    ])
}

fn ord_line(code: &str, qty: RequestedQuantity) -> OrderLineInput {
    OrderLineInput {
        product_code: code.to_owned(),
        requested_quantity: qty,
    }
}

fn run_ordering_rules() -> Vec<RuleOutcome> {
    vec![
        check_rule("BR-GEN-001", 3, || {
            let fp1 = sha256_hex(&encode_canonical(&CanonicalValue::obj(vec![
                ("b", CanonicalValue::Int(2)),
                ("a", CanonicalValue::Int(1)),
            ])));
            let fp2 = sha256_hex(&encode_canonical(&CanonicalValue::obj(vec![
                ("a", CanonicalValue::Int(1)),
                ("b", CanonicalValue::Int(2)),
            ])));
            ensure!(fp1 == fp2, "canonical fingerprint must ignore key order");
            ensure!(
                command::check_journal::<&str, &str>(None, &fp1, "conflict") == Ok(None),
                "absent journal must be Fresh"
            );
            ensure!(
                command::check_journal(Some((fp1.clone(), "ans")), &fp2, "conflict")
                    == Ok(Some("ans")),
                "matching fingerprint must Replay"
            );
            ensure!(
                command::check_journal(Some(("other".to_owned(), "ans")), &fp1, "conflict")
                    == Err("conflict"),
                "differing fingerprint must Conflict"
            );
            Ok(())
        }),
        check_rule("BR-GEN-002", 2, || {
            let (ord, _) = order::place(
                "O-1001".to_owned(),
                "CUST-1".to_owned(),
                "ada@example.com".to_owned(),
                d("2026-03-04"),
                ord_addr(),
                &[ord_line("ITEM-1500", RequestedQuantity::Pieces(1))],
                &ord_cat(),
                ts("2026-03-02T10:15:00Z"),
            )
            .map_err(|e| format!("{e:?}"))?;
            ensure!(
                order::cancel(Some(&ord), "CUST-2", ts("2026-03-02T10:20:00Z"))
                    == Err(CancelRefusal::OrderNotFound),
                "other customer cancel must return OrderNotFound"
            );
            ensure!(
                order::cancel(Some(&ord), "CUST-1", ts("2026-03-02T10:20:00Z")).is_ok(),
                "owner customer cancel must succeed"
            );
            Ok(())
        }),
        check_rule("BR-ORD-001", 4, || {
            ensure!(
                catalogue::add_product(None, "P-1", "Penny", "unit", 1).is_ok(),
                "1c ok"
            );
            ensure!(
                catalogue::add_product(None, "PEAR", "Pears", "weighed", 201).is_ok(),
                "201c ok"
            );
            ensure!(
                catalogue::add_product(None, "P-0", "Zero", "unit", 0)
                    == Err(CatalogueRefusal::ProductPriceBelowOneCent),
                "0c refused"
            );
            ensure!(
                catalogue::add_product(None, "P-N", "Neg", "unit", -100)
                    == Err(CatalogueRefusal::ProductPriceBelowOneCent),
                "-100c refused"
            );
            Ok(())
        }),
        check_rule("BR-ORD-002", 3, || {
            ensure!(
                order::place(
                    "O-1".to_owned(),
                    "CUST-1".to_owned(),
                    "ada@example.com".to_owned(),
                    d("2026-03-04"),
                    ord_addr(),
                    &[],
                    &ord_cat(),
                    ts("2026-03-02T10:15:00Z"),
                ) == Err(PlacementRefusal::OrderRequestInvalid(vec![
                    PlacementViolation::NoOrderLine
                ])),
                "0 lines refused"
            );
            Ok(())
        }),
        check_rule("BR-ORD-003", 2, || {
            ensure!(
                order::place(
                    "O-1".to_owned(),
                    "CUST-1".to_owned(),
                    "ada@example.com".to_owned(),
                    d("2026-03-04"),
                    ord_addr(),
                    &[
                        ord_line("PEAR-CONF", RequestedQuantity::Grams(500)),
                        ord_line("PEAR-CONF", RequestedQuantity::Grams(500)),
                    ],
                    &ord_cat(),
                    ts("2026-03-02T10:15:00Z"),
                ) == Err(PlacementRefusal::OrderRequestInvalid(vec![
                    PlacementViolation::ProductRepeated("PEAR-CONF".to_owned())
                ])),
                "duplicate code refused"
            );
            Ok(())
        }),
        check_rule("BR-ORD-004", 3, || {
            let mut cat = ord_cat();
            cat.get_mut("PEAR-CONF").unwrap().offer_status = OfferStatus::Withdrawn;
            ensure!(
                order::place(
                    "O-1".to_owned(),
                    "CUST-1".to_owned(),
                    "ada@example.com".to_owned(),
                    d("2026-03-04"),
                    ord_addr(),
                    &[ord_line("PEAR-CONF", RequestedQuantity::Grams(500))],
                    &cat,
                    ts("2026-03-02T10:15:00Z"),
                ) == Err(PlacementRefusal::OrderRequestInvalid(vec![
                    PlacementViolation::ProductNotOnOffer("PEAR-CONF".to_owned())
                ])),
                "withdrawn product refused"
            );
            ensure!(
                order::place(
                    "O-1".to_owned(),
                    "CUST-1".to_owned(),
                    "ada@example.com".to_owned(),
                    d("2026-03-04"),
                    ord_addr(),
                    &[ord_line("FIG-FRESH", RequestedQuantity::Grams(500))],
                    &ord_cat(),
                    ts("2026-03-02T10:15:00Z"),
                ) == Err(PlacementRefusal::OrderRequestInvalid(vec![
                    PlacementViolation::ProductNotOnOffer("FIG-FRESH".to_owned())
                ])),
                "unknown product refused"
            );
            Ok(())
        }),
        check_rule("BR-ORD-005", 4, || {
            ensure!(types::is_valid_requested_weight(50), "50g valid");
            ensure!(types::is_valid_requested_weight(10_000), "10000g valid");
            ensure!(!types::is_valid_requested_weight(0), "0g invalid");
            ensure!(!types::is_valid_requested_weight(520), "520g invalid");
            ensure!(!types::is_valid_requested_weight(10_050), "10050g invalid");
            Ok(())
        }),
        check_rule("BR-ORD-006", 3, || {
            ensure!(types::is_valid_requested_pieces(1), "1pc valid");
            ensure!(types::is_valid_requested_pieces(50), "50pc valid");
            ensure!(!types::is_valid_requested_pieces(0), "0pc invalid");
            ensure!(!types::is_valid_requested_pieces(51), "51pc invalid");
            Ok(())
        }),
        check_rule("BR-ORD-007", 2, || {
            ensure!(
                pricing::order_cut_off(d("2026-03-04")) == ts("2026-03-03T20:00:00Z"),
                "winter GMT cut-off"
            );
            ensure!(
                pricing::order_cut_off(d("2026-07-16")) == ts("2026-07-15T19:00:00Z"),
                "summer BST cut-off"
            );
            Ok(())
        }),
        check_rule("BR-ORD-008", 4, || {
            ensure!(
                order::place(
                    "O-1".to_owned(),
                    "CUST-1".to_owned(),
                    "ada@example.com".to_owned(),
                    d("2026-03-04"),
                    ord_addr(),
                    &[ord_line("ITEM-1500", RequestedQuantity::Pieces(1))],
                    &ord_cat(),
                    ts("2026-03-03T19:59:00Z"),
                )
                .is_ok(),
                "19:59 before cut-off allowed"
            );
            ensure!(
                order::place(
                    "O-1".to_owned(),
                    "CUST-1".to_owned(),
                    "ada@example.com".to_owned(),
                    d("2026-03-04"),
                    ord_addr(),
                    &[ord_line("ITEM-1500", RequestedQuantity::Pieces(1))],
                    &ord_cat(),
                    ts("2026-03-03T20:00:00Z"),
                ) == Err(PlacementRefusal::OrderRequestInvalid(vec![
                    PlacementViolation::OrderCutOffReached(ts("2026-03-03T20:00:00Z"))
                ])),
                "20:00 exact cut-off refused"
            );
            Ok(())
        }),
        check_rule("BR-ORD-009", 2, || {
            let (ord, _) = order::place(
                "O-1".to_owned(),
                "CUST-1".to_owned(),
                "ada@example.com".to_owned(),
                d("2026-03-04"),
                ord_addr(),
                &[
                    ord_line("PEAR-CONF", RequestedQuantity::Grams(500)),
                    ord_line("APPL-GALA", RequestedQuantity::Grams(500)),
                    ord_line("OIL-OLIV-1L", RequestedQuantity::Pieces(2)),
                ],
                &ord_cat(),
                ts("2026-03-02T10:15:00Z"),
            )
            .map_err(|e| format!("{e:?}"))?;
            ensure!(
                ord.lines[0].agreed_price_cents == 201,
                "agreed price locked"
            );
            Ok(())
        }),
        check_rule("BR-ORD-010", 4, || {
            ensure!(
                pricing::exact_requested_millicents(201, RequestedQuantity::Grams(500)) == 100_500,
                "500g @ 201"
            );
            ensure!(
                pricing::exact_picked_millicents(201, PickedQuantity::Grams(540)) == 108_540,
                "540g @ 201"
            );
            ensure!(
                pricing::exact_picked_millicents(201, PickedQuantity::Grams(0)) == 0,
                "0g @ 201"
            );
            ensure!(
                pricing::exact_requested_millicents(890, RequestedQuantity::Pieces(2)) == 1_780_000,
                "2pcs @ 890"
            );
            Ok(())
        }),
        check_rule("BR-ORD-011", 5, || {
            ensure!(
                pricing::round_half_up_cents(1_981_000) == 1981,
                "1981 exact"
            );
            ensure!(
                pricing::round_half_up_cents(2_001_100) == 2001,
                "2001.1 down"
            );
            ensure!(
                pricing::round_half_up_cents(1_888_540) == 1889,
                "1888.54 up"
            );
            ensure!(
                pricing::round_half_up_cents(100_500) == 101,
                "100.5 half up"
            );
            ensure!(pricing::round_half_up_cents(1) == 0, "0.001 down");
            Ok(())
        }),
        check_rule("BR-ORD-012", 3, || {
            ensure!(
                pricing::allocate_line_amounts(&[100_500, 100_500, 1_780_000])
                    == (1981, vec![101, 100, 1780]),
                "tie break by position"
            );
            ensure!(
                pricing::allocate_line_amounts(&[108_540, 0, 1_780_000])
                    == (1889, vec![109, 0, 1780]),
                "final worked example"
            );
            ensure!(
                pricing::allocate_line_amounts(&[33_400, 33_400, 33_400])
                    == (100, vec![34, 33, 33]),
                "3-way tie"
            );
            Ok(())
        }),
        check_rule("BR-ORD-013", 2, || {
            ensure!(
                order::place(
                    "O-1".to_owned(),
                    "CUST-1".to_owned(),
                    "ada@example.com".to_owned(),
                    d("2026-03-04"),
                    ord_addr(),
                    &[ord_line("ITEM-1500", RequestedQuantity::Pieces(1))],
                    &ord_cat(),
                    ts("2026-03-02T10:15:00Z"),
                )
                .is_ok(),
                "15.00 ok"
            );
            ensure!(
                order::place(
                    "O-1".to_owned(),
                    "CUST-1".to_owned(),
                    "ada@example.com".to_owned(),
                    d("2026-03-04"),
                    ord_addr(),
                    &[ord_line("ITEM-1499", RequestedQuantity::Pieces(1))],
                    &ord_cat(),
                    ts("2026-03-02T10:15:00Z"),
                ) == Err(PlacementRefusal::BelowMinimumOrderValue {
                    estimated_merchandise_total_cents: 1499,
                    minimum_cents: 1500,
                }),
                "14.99 refused"
            );
            Ok(())
        }),
        check_rule("BR-ORD-014", 3, || {
            ensure!(pricing::delivery_fee_cents(1981) == 490, "19.81 -> 4.90");
            ensure!(pricing::delivery_fee_cents(3999) == 490, "39.99 -> 4.90");
            ensure!(pricing::delivery_fee_cents(4000) == 0, "40.00 -> 0.00");
            Ok(())
        }),
        check_rule("BR-ORD-015", 3, || {
            let (ord, _) = order::place(
                "O-1001".to_owned(),
                "CUST-1".to_owned(),
                "ada@example.com".to_owned(),
                d("2026-03-04"),
                ord_addr(),
                &[
                    ord_line("PEAR-CONF", RequestedQuantity::Grams(500)),
                    ord_line("APPL-GALA", RequestedQuantity::Grams(500)),
                    ord_line("OIL-OLIV-1L", RequestedQuantity::Pieces(2)),
                ],
                &ord_cat(),
                ts("2026-03-02T10:15:00Z"),
            )
            .map_err(|e| format!("{e:?}"))?;
            ensure!(
                ord.maximum_merchandise_total_cents == 2001,
                "max merch 2001"
            );
            ensure!(ord.maximum_total_cents == 2491, "max total 2491");
            Ok(())
        }),
        check_rule("BR-ORD-016", 2, || {
            let (ord, _) = order::place(
                "O-1001".to_owned(),
                "CUST-1".to_owned(),
                "ada@example.com".to_owned(),
                d("2026-03-04"),
                ord_addr(),
                &[
                    ord_line("PEAR-CONF", RequestedQuantity::Grams(500)),
                    ord_line("APPL-GALA", RequestedQuantity::Grams(500)),
                    ord_line("OIL-OLIV-1L", RequestedQuantity::Pieces(2)),
                ],
                &ord_cat(),
                ts("2026-03-02T10:15:00Z"),
            )
            .map_err(|e| format!("{e:?}"))?;
            let (conf, _) = order::confirm(&ord, 2491, ts("2026-03-02T10:17:00Z"));
            let (fin, _) = order::finalize_total(
                &conf,
                &HashMap::from([
                    ("PEAR-CONF".to_owned(), PickedQuantity::Grams(540)),
                    ("APPL-GALA".to_owned(), PickedQuantity::Grams(0)),
                    ("OIL-OLIV-1L".to_owned(), PickedQuantity::Pieces(2)),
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
                "worked final total 1889/2379"
            );
            Ok(())
        }),
        check_rule("BR-ORD-017", 2, || {
            let (ord, _) = order::place(
                "O-1001".to_owned(),
                "CUST-1".to_owned(),
                "ada@example.com".to_owned(),
                d("2026-03-04"),
                ord_addr(),
                &[ord_line("ITEM-1500", RequestedQuantity::Pieces(1))],
                &ord_cat(),
                ts("2026-03-02T10:15:00Z"),
            )
            .map_err(|e| format!("{e:?}"))?;
            let (conf, evts) = order::confirm(&ord, 1990, ts("2026-03-02T10:17:00Z"));
            ensure!(
                matches!(conf.stage, OrderStage::Confirmed { .. }),
                "confirms"
            );
            ensure!(evts.len() == 1, "emits OrderConfirmed");
            let (can, _, _) =
                order::cancel(Some(&ord), "CUST-1", ts("2026-03-02T10:16:00Z")).unwrap();
            let (after, no_evts) = order::confirm(&can, 1990, ts("2026-03-02T10:17:00Z"));
            ensure!(
                matches!(after.stage, OrderStage::Cancelled { .. }),
                "stays cancelled"
            );
            ensure!(no_evts.is_empty(), "no event after cancel");
            Ok(())
        }),
        check_rule("BR-ORD-018", 3, || {
            let (ord, _) = order::place(
                "O-1001".to_owned(),
                "CUST-1".to_owned(),
                "ada@example.com".to_owned(),
                d("2026-03-04"),
                ord_addr(),
                &[ord_line("ITEM-1500", RequestedQuantity::Pieces(1))],
                &ord_cat(),
                ts("2026-03-02T10:15:00Z"),
            )
            .map_err(|e| format!("{e:?}"))?;
            ensure!(
                order::cancel(Some(&ord), "CUST-1", ts("2026-03-03T19:59:59Z")).is_ok(),
                "before cut-off ok"
            );
            ensure!(
                order::cancel(Some(&ord), "CUST-1", ts("2026-03-03T20:00:00Z"))
                    == Err(CancelRefusal::OrderCutOffReached(ts(
                        "2026-03-03T20:00:00Z"
                    ))),
                "at cut-off refused"
            );
            Ok(())
        }),
        check_rule("BR-ORD-019", 3, || {
            let (ord, _) = order::place(
                "O-1001".to_owned(),
                "CUST-1".to_owned(),
                "ada@example.com".to_owned(),
                d("2026-03-04"),
                ord_addr(),
                &[ord_line("ITEM-1500", RequestedQuantity::Pieces(1))],
                &ord_cat(),
                ts("2026-03-02T10:15:00Z"),
            )
            .map_err(|e| format!("{e:?}"))?;
            let (lapsed, _) = order::cancel_lapsed(&ord, ts("2026-03-03T20:00:00Z"));
            ensure!(
                matches!(
                    lapsed.stage,
                    OrderStage::Cancelled {
                        reason: CancellationReason::PaymentLapsed,
                        ..
                    }
                ),
                "lapsed cancels"
            );
            let (conf, _) = order::confirm(&ord, 1990, ts("2026-03-02T10:17:00Z"));
            let (unf, _) = order::cancel_unfulfillable(&conf, ts("2026-03-04T07:40:00Z"));
            ensure!(
                matches!(
                    unf.stage,
                    OrderStage::Cancelled {
                        reason: CancellationReason::ShipmentUnfulfillable,
                        ..
                    }
                ),
                "unfulfillable cancels"
            );
            Ok(())
        }),
        check_rule("BR-ORD-020", 4, || {
            let (ord, _) = order::place(
                "O-1001".to_owned(),
                "CUST-1".to_owned(),
                "ada@example.com".to_owned(),
                d("2026-03-04"),
                ord_addr(),
                &[ord_line("ITEM-1500", RequestedQuantity::Pieces(1))],
                &ord_cat(),
                ts("2026-03-02T10:15:00Z"),
            )
            .unwrap();
            let (conf, _) = order::confirm(&ord, 1990, ts("2026-03-02T10:17:00Z"));
            let (fin, _) = order::finalize_total(
                &conf,
                &HashMap::from([("ITEM-1500".to_owned(), PickedQuantity::Pieces(1))]),
                ts("2026-03-04T07:40:00Z"),
            );
            let disp = order::record_dispatch(
                &fin,
                "C-1".to_owned(),
                "TRACK-22".to_owned(),
                ts("2026-03-04T08:30:00Z"),
                ts("2026-03-04T08:30:00Z"),
            );
            let (_, lost_evts) = order::record_delivery_failure(
                &disp,
                FailureReason::ParcelLost,
                || "REF-1".to_owned(),
                ts("2026-03-04T11:20:00Z"),
            );
            ensure!(lost_evts.len() == 2, "parcel lost grants refund");
            let (_, abs_evts) = order::record_delivery_failure(
                &disp,
                FailureReason::RecipientAbsent,
                || "REF-2".to_owned(),
                ts("2026-03-04T11:20:00Z"),
            );
            ensure!(
                matches!(
                    abs_evts.as_slice(),
                    [OrderingEvent::OrderUndelivered {
                        delivery_refund: None,
                        ..
                    }]
                ),
                "recipient absent grants no refund"
            );
            Ok(())
        }),
        check_rule("BR-ORD-021", 6, || {
            let (ord, _) = order::place(
                "O-1001".to_owned(),
                "CUST-1".to_owned(),
                "ada@example.com".to_owned(),
                d("2026-03-04"),
                ord_addr(),
                &[ord_line("ITEM-1500", RequestedQuantity::Pieces(1))],
                &ord_cat(),
                ts("2026-03-02T10:15:00Z"),
            )
            .unwrap();
            let (conf, _) = order::confirm(&ord, 1990, ts("2026-03-02T10:17:00Z"));
            let (fin, _) = order::finalize_total(
                &conf,
                &HashMap::from([("ITEM-1500".to_owned(), PickedQuantity::Pieces(1))]),
                ts("2026-03-04T07:40:00Z"),
            );
            let disp = order::record_dispatch(
                &fin,
                "C-1".to_owned(),
                "TRACK-22".to_owned(),
                ts("2026-03-04T08:30:00Z"),
                ts("2026-03-04T08:30:00Z"),
            );
            let del = order::record_delivery(
                &disp,
                ts("2026-03-04T11:20:00Z"),
                ts("2026-03-04T11:20:00Z"),
            );
            ensure!(
                order::request_line_refund(
                    Some(&del),
                    "CUST-1",
                    "ITEM-1500",
                    "poor-quality",
                    "REF-1".to_owned(),
                    ts("2026-03-06T11:20:00Z"),
                )
                .is_ok(),
                "exact 48h boundary allowed"
            );
            ensure!(
                matches!(
                    order::request_line_refund(
                        Some(&del),
                        "CUST-1",
                        "ITEM-1500",
                        "poor-quality",
                        "REF-2".to_owned(),
                        ts("2026-03-06T11:20:01Z"),
                    ),
                    Err(LineRefundRefusal::OutsideRefundWindow { .. })
                ),
                "48h + 1s refused"
            );
            Ok(())
        }),
        check_rule("BR-ORD-022", 2, || {
            ensure!(
                types::blank_address_fields(&ord_addr()).is_empty(),
                "valid addr ok"
            );
            let mut bad = ord_addr();
            bad.postcode = "   ".to_owned();
            ensure!(
                types::blank_address_fields(&bad) == vec!["postcode"],
                "blank postcode detected"
            );
            Ok(())
        }),
        check_rule("BR-ORD-023", 3, || {
            ensure!(
                catalogue::add_product(None, "   ", "Pears", "weighed", 201)
                    == Err(CatalogueRefusal::ProductCodeBlank),
                "blank code refused"
            );
            ensure!(
                catalogue::add_product(None, "P-1", "   ", "weighed", 201)
                    == Err(CatalogueRefusal::ProductNameBlank),
                "blank name refused"
            );
            Ok(())
        }),
        check_rule("BR-ORD-024", 4, || {
            ensure!(
                catalogue::add_product(None, "P-1", "Pears", "by box", 201)
                    == Err(CatalogueRefusal::SellingMethodUnknown),
                "unknown method refused"
            );
            Ok(())
        }),
        check_rule("BR-ORD-025", 4, || {
            let p = catalogue::add_product(None, "P-1", "Pears", "weighed", 201).unwrap();
            ensure!(
                catalogue::add_product(Some(&p), "P-1", "Pears", "weighed", 201)
                    == Err(CatalogueRefusal::ProductCodeTaken),
                "duplicate code refused"
            );
            ensure!(
                catalogue::set_price(None, 200) == Err(CatalogueRefusal::ProductNotFound),
                "missing code refused"
            );
            Ok(())
        }),
        check_rule("BR-ORD-026", 4, || {
            ensure!(
                order::place(
                    "O-1".to_owned(),
                    "CUST-1".to_owned(),
                    "ada@example.com".to_owned(),
                    d("2026-03-04"),
                    ord_addr(),
                    &[ord_line("PEAR-CONF", RequestedQuantity::Pieces(2))],
                    &ord_cat(),
                    ts("2026-03-02T10:15:00Z"),
                ) == Err(PlacementRefusal::OrderRequestInvalid(vec![
                    PlacementViolation::MeasureMismatch {
                        product_code: "PEAR-CONF".to_owned(),
                        selling_method: SellingMethod::Weighed,
                    }
                ])),
                "measure mismatch refused"
            );
            Ok(())
        }),
    ]
}

fn run_billing_rules() -> Vec<RuleOutcome> {
    let open = || {
        payment::open_payment(
            "O-1001".to_owned(),
            "CUST-1".to_owned(),
            2491,
            ts("2026-03-03T20:00:00Z"),
        )
    };
    let auth = || {
        let p = open();
        let (p1, _) =
            payment::initiate_attempt(Some(&p), "CUST-1", "pm-1", ts("2026-03-02T10:17:00Z"), 60)
                .unwrap();
        payment::settle_attempt_reply(
            &p1,
            &ProviderReply::Accepted,
            ts("2026-03-02T10:17:01Z"),
            10,
        )
        .payment
    };
    let cap = || {
        let p = auth();
        let d1 = payment::start_capture(&p, 2379, ts("2026-03-04T07:40:01Z"));
        payment::settle_capture_reply(
            &d1.payment,
            &ProviderReply::Accepted,
            ts("2026-03-04T07:40:02Z"),
        )
        .payment
    };

    vec![
        check_rule("BR-BIL-001", 2, || {
            let p = payment::open_payment(
                "O-1001".to_owned(),
                "CUST-1".to_owned(),
                2491,
                ts("2026-03-03T20:00:00Z"),
            );
            let (_, instr) = payment::initiate_attempt(
                Some(&p),
                "CUST-1",
                "pm-1",
                ts("2026-03-02T10:17:00Z"),
                60,
            )
            .unwrap();
            ensure!(
                matches!(
                    instr,
                    ProviderInstruction::Authorize {
                        amount_cents: 2491,
                        ..
                    }
                ),
                "authorizes exact maximum total"
            );
            Ok(())
        }),
        check_rule("BR-BIL-002", 4, || {
            let p = payment::open_payment(
                "O-1001".to_owned(),
                "CUST-1".to_owned(),
                2491,
                ts("2026-03-03T20:00:00Z"),
            );
            let (p1, _) = payment::initiate_attempt(
                Some(&p),
                "CUST-1",
                "pm-1",
                ts("2026-03-03T19:58:00Z"),
                60,
            )
            .unwrap();
            ensure!(
                payment::initiate_attempt(
                    Some(&p1),
                    "CUST-1",
                    "pm-2",
                    ts("2026-03-03T19:59:00Z"),
                    60
                ) == Err(AttemptRefusal::EarlierAttemptAwaitingReply),
                "concurrent attempt refused"
            );
            ensure!(
                payment::initiate_attempt(
                    Some(&p),
                    "CUST-1",
                    "pm-2",
                    ts("2026-03-03T20:00:00Z"),
                    60
                ) == Err(AttemptRefusal::OrderCutOffReached(ts(
                    "2026-03-03T20:00:00Z"
                ))),
                "at cut-off refused"
            );
            Ok(())
        }),
        check_rule("BR-BIL-003", 5, || {
            let p = payment::open_payment(
                "O-1001".to_owned(),
                "CUST-1".to_owned(),
                2491,
                ts("2026-03-03T20:00:00Z"),
            );
            let dec = payment::lapse(&p, ts("2026-03-03T20:00:00Z"));
            ensure!(
                dec.payment.stage == PaymentStage::Lapsed,
                "open lapses at cut-off"
            );
            let (p1, _) = payment::initiate_attempt(
                Some(&p),
                "CUST-1",
                "pm-1",
                ts("2026-03-03T19:59:30Z"),
                60,
            )
            .unwrap();
            ensure!(
                payment::lapse(&p1, ts("2026-03-03T20:00:00Z"))
                    .payment
                    .stage
                    == p1.stage,
                "awaiting-reply not preempted"
            );
            Ok(())
        }),
        check_rule("BR-BIL-004", 3, || {
            let p = payment::open_payment(
                "O-1001".to_owned(),
                "CUST-1".to_owned(),
                2491,
                ts("2026-03-03T20:00:00Z"),
            );
            let (p1, _) = payment::initiate_attempt(
                Some(&p),
                "CUST-1",
                "pm-1",
                ts("2026-03-02T10:17:00Z"),
                60,
            )
            .unwrap();
            let a = payment::settle_attempt_reply(
                &p1,
                &ProviderReply::Accepted,
                ts("2026-03-02T10:17:01Z"),
                10,
            )
            .payment;
            let z = payment::start_capture(&a, 0, ts("2026-03-04T07:40:01Z"));
            ensure!(
                matches!(
                    z.instructions.as_slice(),
                    [ProviderInstruction::Void { .. }]
                ),
                "0.00 capture uses Void"
            );
            let c = payment::start_capture(&a, 2379, ts("2026-03-04T07:40:01Z"));
            let settled = payment::settle_capture_reply(
                &c.payment,
                &ProviderReply::Accepted,
                ts("2026-03-04T07:40:02Z"),
            );
            ensure!(
                settled.events
                    == vec![BillingEvent::PaymentCaptured {
                        order_number: "O-1001".to_owned(),
                        captured_amount_cents: 2379,
                        released_amount_cents: 112,
                        occurred_at: ts("2026-03-04T07:40:02Z"),
                    }],
                "2379 releases 112"
            );
            Ok(())
        }),
        check_rule("BR-BIL-005", 2, || {
            let a = auth();
            let over = payment::start_capture(&a, 2492, ts("2026-03-04T07:40:01Z"));
            ensure!(
                over.payment.stage == PaymentStage::Authorized,
                "stage preserved"
            );
            ensure!(
                over.escalations.len() == 1
                    && over.escalations[0].kind == BilEsc::CaptureAboveAuthorization,
                "escalates capture above auth"
            );
            Ok(())
        }),
        check_rule("BR-BIL-006", 5, || {
            let c1 = payment::handle_order_cancelled(&open(), ts("2026-03-03T18:00:00Z"));
            ensure!(c1.payment.stage == PaymentStage::Closed, "open closes");
            let c2 = payment::handle_order_cancelled(&auth(), ts("2026-03-03T19:00:00Z"));
            ensure!(
                matches!(
                    c2.instructions.as_slice(),
                    [ProviderInstruction::Void { .. }]
                ),
                "authorized voids"
            );
            Ok(())
        }),
        check_rule("BR-BIL-007", 4, || {
            let c = cap();
            let r1 = payment::handle_refund_granted(&c, "REF-1", 109, ts("2026-03-05T09:00:00Z"));
            let r2 = payment::handle_refund_granted(
                &r1.payment,
                "REF-2",
                2270,
                ts("2026-03-05T09:01:00Z"),
            );
            ensure!(r2.escalations.is_empty(), "exact ceiling allowed");
            let r3 =
                payment::handle_refund_granted(&r2.payment, "REF-3", 1, ts("2026-03-05T09:02:00Z"));
            ensure!(
                r3.escalations.len() == 1 && r3.escalations[0].kind == BilEsc::RefundAboveCapture,
                "above ceiling escalated"
            );
            Ok(())
        }),
        check_rule("BR-BIL-008", 4, || {
            let c = cap();
            let r1 = payment::handle_refund_granted(&c, "REF-1", 109, ts("2026-03-05T09:00:00Z"));
            let dup = payment::handle_refund_granted(
                &r1.payment,
                "REF-1",
                109,
                ts("2026-03-05T09:00:01Z"),
            );
            ensure!(dup.instructions.is_empty(), "duplicate refund no-op");
            Ok(())
        }),
    ]
}

fn run_shipping_rules() -> Vec<RuleOutcome> {
    let make_ship = || {
        shipment::create_shipment(
            "O-1001".to_owned(),
            d("2026-03-04"),
            ts("2026-03-03T20:00:00Z"),
            ShpAddress {
                recipient_name: "Ada".to_owned(),
                street_and_number: "12 High St".to_owned(),
                city: "London".to_owned(),
                postcode: "SW1A 1AA".to_owned(),
            },
            vec![
                ShipmentLine {
                    product_code: "PEAR-CONF".to_owned(),
                    product_name: "Pears".to_owned(),
                    selling_method: ShpMethod::Weighed,
                    requested_quantity: Quantity::Grams(500),
                    picked_quantity: None,
                },
                ShipmentLine {
                    product_code: "OIL-OLIV-1L".to_owned(),
                    product_name: "Olive oil".to_owned(),
                    selling_method: ShpMethod::Unit,
                    requested_quantity: Quantity::Pieces(2),
                    picked_quantity: None,
                },
            ],
        )
    };
    let make_picked = || {
        shipment::pick(
            Some(&make_ship()),
            &[
                PickLineInput {
                    product_code: "PEAR-CONF".to_owned(),
                    picked_quantity: Quantity::Grams(540),
                },
                PickLineInput {
                    product_code: "OIL-OLIV-1L".to_owned(),
                    picked_quantity: Quantity::Pieces(2),
                },
            ],
            ts("2026-03-04T07:40:00Z"),
        )
        .unwrap()
        .0
    };
    let make_dispatched = || {
        shipment::dispatch(
            Some(&make_picked()),
            "C-1",
            "TRACK-22",
            ts("2026-03-04T08:30:00Z"),
            false,
            ts("2026-03-04T08:30:00Z"),
        )
        .unwrap()
        .0
    };

    vec![
        check_rule("BR-SHP-001", 2, || {
            let s = make_ship();
            ensure!(
                s.stage == ShipmentStage::AwaitingPicking,
                "starts awaiting-picking"
            );
            Ok(())
        }),
        check_rule("BR-SHP-002", 3, || {
            let s = make_ship();
            ensure!(
                shipment::pick(
                    Some(&s),
                    &[
                        PickLineInput {
                            product_code: "PEAR-CONF".to_owned(),
                            picked_quantity: Quantity::Grams(500),
                        },
                        PickLineInput {
                            product_code: "OIL-OLIV-1L".to_owned(),
                            picked_quantity: Quantity::Pieces(2),
                        },
                    ],
                    ts("2026-03-03T19:59:59Z"),
                ) == Err(PickRefusal::OrderCutOffNotReached(ts(
                    "2026-03-03T20:00:00Z"
                ))),
                "before cut-off refused"
            );
            Ok(())
        }),
        check_rule("BR-SHP-003", 3, || {
            let s = make_ship();
            ensure!(
                s.lines[0].upper_weight_limit_grams() == Some(550),
                "500g -> 550g"
            );
            Ok(())
        }),
        check_rule("BR-SHP-004", 3, || {
            let s = make_ship();
            ensure!(
                shipment::pick(
                    Some(&s),
                    &[
                        PickLineInput {
                            product_code: "PEAR-CONF".to_owned(),
                            picked_quantity: Quantity::Grams(551),
                        },
                        PickLineInput {
                            product_code: "OIL-OLIV-1L".to_owned(),
                            picked_quantity: Quantity::Pieces(2),
                        },
                    ],
                    ts("2026-03-04T07:40:00Z"),
                ) == Err(PickRefusal::PickingResultInvalid(vec![
                    PickingViolation::WeightOutOfBounds {
                        product_code: "PEAR-CONF".to_owned(),
                        upper_weight_limit_grams: 550,
                    }
                ])),
                "551g refused"
            );
            Ok(())
        }),
        check_rule("BR-SHP-005", 3, || {
            let s = make_ship();
            ensure!(
                shipment::pick(
                    Some(&s),
                    &[
                        PickLineInput {
                            product_code: "PEAR-CONF".to_owned(),
                            picked_quantity: Quantity::Grams(500),
                        },
                        PickLineInput {
                            product_code: "OIL-OLIV-1L".to_owned(),
                            picked_quantity: Quantity::Pieces(3),
                        },
                    ],
                    ts("2026-03-04T07:40:00Z"),
                ) == Err(PickRefusal::PickingResultInvalid(vec![
                    PickingViolation::PieceCountOutOfBounds {
                        product_code: "OIL-OLIV-1L".to_owned(),
                        requested_pieces: 2,
                    }
                ])),
                "3pcs > 2pcs refused"
            );
            Ok(())
        }),
        check_rule("BR-SHP-006", 4, || {
            let s = make_ship();
            ensure!(
                shipment::pick(
                    Some(&s),
                    &[PickLineInput {
                        product_code: "PEAR-CONF".to_owned(),
                        picked_quantity: Quantity::Grams(500),
                    }],
                    ts("2026-03-04T07:40:00Z"),
                ) == Err(PickRefusal::PickingResultInvalid(vec![
                    PickingViolation::LineNotCovered("OIL-OLIV-1L".to_owned())
                ])),
                "missing line refused"
            );
            Ok(())
        }),
        check_rule("BR-SHP-007", 2, || {
            let (unf, _) = shipment::pick(
                Some(&make_ship()),
                &[
                    PickLineInput {
                        product_code: "PEAR-CONF".to_owned(),
                        picked_quantity: Quantity::Grams(0),
                    },
                    PickLineInput {
                        product_code: "OIL-OLIV-1L".to_owned(),
                        picked_quantity: Quantity::Pieces(0),
                    },
                ],
                ts("2026-03-04T07:40:00Z"),
            )
            .unwrap();
            ensure!(
                unf.stage.as_str() == "unfulfillable",
                "all-zero -> unfulfillable"
            );
            Ok(())
        }),
        check_rule("BR-SHP-008", 4, || {
            let err = shipment::dispatch(
                Some(&make_ship()),
                "C-1",
                "TRACK-22",
                ts("2026-03-04T08:30:00Z"),
                false,
                ts("2026-03-04T08:30:00Z"),
            )
            .unwrap_err();
            ensure!(
                err.refusal == DispatchRefusal::ShipmentNotPicked("awaiting-picking"),
                "only picked may dispatch"
            );
            Ok(())
        }),
        check_rule("BR-SHP-009", 5, || {
            ensure!(shipment::is_valid_tracking_number("TRACK-22"), "valid");
            ensure!(!shipment::is_valid_tracking_number(""), "empty invalid");
            ensure!(
                !shipment::is_valid_tracking_number(" TRACK-22"),
                "leading space invalid"
            );
            ensure!(
                !shipment::is_valid_tracking_number(&"A".repeat(65)),
                "65 chars invalid"
            );
            Ok(())
        }),
        check_rule("BR-SHP-010", 5, || {
            let d = make_dispatched();
            ensure!(
                shipment::dispatch(
                    Some(&d),
                    "C-1",
                    "TRACK-22",
                    ts("2026-03-04T08:30:00Z"),
                    true,
                    ts("2026-03-04T08:35:00Z"),
                )
                .is_ok(),
                "identical replay ok"
            );
            ensure!(
                shipment::dispatch(
                    Some(&d),
                    "C-1",
                    "TRACK-99",
                    ts("2026-03-04T08:30:00Z"),
                    false,
                    ts("2026-03-04T08:35:00Z"),
                )
                .unwrap_err()
                .refusal
                    == DispatchRefusal::DispatchConflict,
                "different tracking conflicts"
            );
            Ok(())
        }),
        check_rule("BR-SHP-011", 4, || {
            let (del, _) = shipment::report_delivery_outcome(
                Some(&make_dispatched()),
                "C-1",
                DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
                ts("2026-03-04T11:20:00Z"),
            )
            .unwrap();
            ensure!(
                shipment::report_delivery_outcome(
                    Some(&del),
                    "C-1",
                    DeliveryOutcomeInput::Failed(ShpFailureReason::ParcelLost),
                    ts("2026-03-04T11:25:00Z"),
                ) == Err(DeliveryOutcomeRefusal::DeliveryOutcomeConflict),
                "conflicting outcome refused"
            );
            Ok(())
        }),
        check_rule("BR-SHP-012", 4, || {
            let (_, esc) =
                shipment::cancel_shipment(&make_dispatched(), ts("2026-03-04T12:00:00Z"));
            ensure!(
                esc.is_some_and(|e| e.kind == ShpEsc::CancelledAfterHandover),
                "cancel post-handover escalates"
            );
            Ok(())
        }),
        check_rule("BR-SHP-013", 5, || {
            ensure!(
                matches!(
                    shipment::report_delivery_outcome(
                        Some(&make_dispatched()),
                        "C-1",
                        DeliveryOutcomeInput::Delivered(ts("2026-03-04T08:29:00Z")),
                        ts("2026-03-04T11:20:00Z"),
                    ),
                    Err(DeliveryOutcomeRefusal::DeliveryTimestampOutOfBounds { .. })
                ),
                "delivered before handover refused"
            );
            Ok(())
        }),
        check_rule("BR-SHP-014", 2, || {
            ensure!(
                shipment::report_delivery_outcome(
                    Some(&make_dispatched()),
                    "C-2",
                    DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
                    ts("2026-03-04T11:20:00Z"),
                ) == Err(DeliveryOutcomeRefusal::NotTheDispatchingCarrier),
                "wrong carrier refused"
            );
            Ok(())
        }),
        check_rule("BR-SHP-015", 5, || {
            ensure!(
                matches!(
                    shipment::dispatch(
                        Some(&make_picked()),
                        "C-1",
                        "TRACK-15",
                        ts("2026-03-04T07:39:00Z"),
                        false,
                        ts("2026-03-04T08:30:00Z"),
                    )
                    .unwrap_err()
                    .refusal,
                    DispatchRefusal::HandoverTimestampOutOfBounds { .. }
                ),
                "handover before pick refused"
            );
            Ok(())
        }),
    ]
}

fn run_notifications_rules() -> Vec<RuleOutcome> {
    vec![
        check_rule("BR-NTF-001", 3, || {
            let (u, early) = recipient::on_payment_declined(
                None,
                "O-1001",
                "e-decl",
                "insufficient funds",
                ts("2026-03-02T10:17:00Z"),
            );
            ensure!(early.is_empty(), "held while unknown");
            ensure!(
                matches!(u.standing, RecipientStanding::Unknown { .. }),
                "unknown standing"
            );
            let (_, flushed) = recipient::on_order_placed(
                Some(&u),
                "O-1001",
                "e-placed",
                "ada@example.com",
                2471,
                2491,
                ts("2026-03-03T20:00:00Z"),
                ts("2026-03-02T10:15:00Z"),
            );
            ensure!(
                flushed.len() == 2
                    && flushed[0].kind == LetterKind::AwaitingPayment
                    && flushed[1].kind == LetterKind::AttemptDeclined,
                "flushes waiting news in order"
            );
            Ok(())
        }),
        check_rule("BR-NTF-002", 6, || {
            let (active, _) = recipient::on_order_placed(
                None,
                "O-1001",
                "e-0",
                "ada@example.com",
                2471,
                2491,
                ts("2026-03-03T20:00:00Z"),
                ts("2026-03-02T10:15:00Z"),
            );
            let (cancelled, _) = recipient::on_order_cancelled(
                Some(&active),
                "O-1001",
                "e-can",
                "customer-request",
                ts("2026-03-03T18:00:00Z"),
            );
            let can = cancelled.unwrap();
            let (_, disp) = recipient::on_shipment_dispatched(
                Some(&can),
                "O-1001",
                "e-disp",
                "C-1",
                "TRACK-22",
                ts("2026-03-04T08:30:00Z"),
            );
            ensure!(disp.is_empty(), "dispatched suppressed after cancel");
            let (_, ref_ls) = recipient::on_payment_refunded(
                Some(&can),
                "O-1001",
                "e-ref",
                109,
                ts("2026-03-05T09:00:01Z"),
            );
            ensure!(
                ref_ls.len() == 1 && ref_ls[0].kind == LetterKind::Refunded,
                "refunded never suppressed"
            );
            Ok(())
        }),
        check_rule("BR-NTF-003", 5, || {
            let co_w = ts("2026-03-03T20:00:00Z");
            let w_open = recipient::classify_window(co_w, ts("2026-03-03T19:59:59Z"));
            ensure!(
                recipient::window_phrase(w_open) == "open until 2026-03-03 20:00:00 GMT",
                "winter GMT wording"
            );
            ensure!(
                recipient::classify_window(co_w, co_w) == ActionWindow::Closed,
                "exact cut-off closed"
            );
            let co_s = ts("2026-07-03T19:00:00Z");
            let s_open = recipient::classify_window(co_s, ts("2026-07-03T18:59:59Z"));
            ensure!(
                recipient::window_phrase(s_open) == "open until 2026-07-03 20:00:00 BST",
                "summer BST wording"
            );
            Ok(())
        }),
    ]
}

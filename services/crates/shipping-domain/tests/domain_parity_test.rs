//! Domain parity tests mirroring every Gleam shipping domain test (BR-SHP-001..BR-SHP-015 + shipment invariants),
//! plus same-second truncated-clock pick/dispatch and UC-007 3d escalation guard tests.
//! @implements BR-SHP-001, BR-SHP-002, BR-SHP-003, BR-SHP-004, BR-SHP-005, BR-SHP-006, BR-SHP-007, BR-SHP-008, BR-SHP-009, BR-SHP-010, BR-SHP-011, BR-SHP-012, BR-SHP-013, BR-SHP-014, BR-SHP-015, UC-005, UC-006, UC-007, UC-008, SHP-R001, SHP-R002, ADR-0009

use chrono::{DateTime, NaiveDate, Timelike, Utc};
use clock::{Clock, SystemClock};
use shipping_domain::shipment::{
    self, DeliveryAddress, DeliveryOutcomeInput, DeliveryOutcomeRefusal, DispatchError,
    DispatchRefusal, EscalationKind, FailureReason, PickLineInput, PickRefusal, PickingProblem,
    PickingViolation, Quantity, SellingMethod, Shipment, ShipmentLine, ShipmentStage,
    ShippingEvent,
};

fn ts(s: &str) -> DateTime<Utc> {
    clock::parse_rfc3339_utc(s).unwrap()
}

fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn addr() -> DeliveryAddress {
    DeliveryAddress {
        recipient_name: "Ada".to_owned(),
        street_and_number: "12 High St".to_owned(),
        city: "London".to_owned(),
        postcode: "SW1A 1AA".to_owned(),
    }
}

fn line(code: &str, name: &str, method: SellingMethod, qty: Quantity) -> ShipmentLine {
    ShipmentLine {
        product_code: code.to_owned(),
        product_name: name.to_owned(),
        selling_method: method,
        requested_quantity: qty,
        picked_quantity: None,
    }
}

fn pick_in(code: &str, qty: Quantity) -> PickLineInput {
    PickLineInput {
        product_code: code.to_owned(),
        picked_quantity: qty,
    }
}

fn base_lines() -> Vec<ShipmentLine> {
    vec![
        line(
            "PEAR-CONF",
            "Conference pears",
            SellingMethod::Weighed,
            Quantity::Grams(500),
        ),
        line(
            "APPL-GALA",
            "Gala apples",
            SellingMethod::Weighed,
            Quantity::Grams(500),
        ),
        line(
            "OIL-OLIV-1L",
            "Olive oil",
            SellingMethod::Unit,
            Quantity::Pieces(2),
        ),
    ]
}

fn base_shipment() -> Shipment {
    shipment::create_shipment(
        "O-1001".to_owned(),
        d("2026-03-04"),
        ts("2026-03-03T20:00:00Z"),
        addr(),
        None,
        base_lines(),
    )
}

fn picked_shipment() -> Shipment {
    let (s, _) = shipment::pick(
        Some(&base_shipment()),
        &[
            pick_in("PEAR-CONF", Quantity::Grams(540)),
            pick_in("APPL-GALA", Quantity::Grams(0)),
            pick_in("OIL-OLIV-1L", Quantity::Pieces(2)),
        ],
        ts("2026-03-04T07:40:00Z"),
    )
    .unwrap();
    s
}

fn dispatched_shipment() -> Shipment {
    let (s, _) = shipment::dispatch(
        Some(&picked_shipment()),
        "C-1",
        "TRACK-22",
        ts("2026-03-04T08:30:00Z"),
        false,
        ts("2026-03-04T08:30:00Z"),
    )
    .unwrap();
    s
}

fn refusal(r: DispatchRefusal) -> DispatchError {
    DispatchError {
        refusal: r,
        escalation: None,
    }
}

// --- BR-SHP-001 (2 rows) ---

#[test]
fn br_shp_001_row_1_creates_single_awaiting_picking_shipment() {
    let s = base_shipment();
    assert_eq!(s.stage, ShipmentStage::AwaitingPicking);
    assert_eq!(s.lines.len(), 3);
}

#[test]
fn br_shp_001_row_2_duplicate_order_confirmed_preserves_existing_shipment() {
    // Once created and picked, re-submitting the identical pick is an idempotent no-op preserving `picked`,
    // and the existing shipment's stage is never reset back to awaiting-picking.
    let s = picked_shipment();
    assert_eq!(s.stage.as_str(), "picked");
    let (replayed, evt) = shipment::pick(
        Some(&s),
        &[
            pick_in("PEAR-CONF", Quantity::Grams(540)),
            pick_in("APPL-GALA", Quantity::Grams(0)),
            pick_in("OIL-OLIV-1L", Quantity::Pieces(2)),
        ],
        ts("2026-03-04T07:41:00Z"),
    )
    .unwrap();
    assert_eq!(replayed.stage.as_str(), "picked");
    assert!(evt.is_none());
}

// --- BR-SHP-002 (3 rows) ---

#[test]
fn br_shp_002_row_1_pick_before_cutoff_refused() {
    assert_eq!(
        shipment::pick(
            Some(&base_shipment()),
            &[
                pick_in("PEAR-CONF", Quantity::Grams(500)),
                pick_in("APPL-GALA", Quantity::Grams(500)),
                pick_in("OIL-OLIV-1L", Quantity::Pieces(2)),
            ],
            ts("2026-03-03T19:59:00Z"),
        ),
        Err(PickRefusal::OrderCutOffNotReached(ts(
            "2026-03-03T20:00:00Z"
        )))
    );
    assert!(shipment::picking_list(&[base_shipment()], ts("2026-03-03T19:59:00Z")).is_empty());
}

#[test]
fn br_shp_002_row_2_pick_at_exact_cutoff_allowed() {
    assert_eq!(
        shipment::picking_list(&[base_shipment()], ts("2026-03-03T20:00:00Z")).len(),
        1
    );
    let (s, evt) = shipment::pick(
        Some(&base_shipment()),
        &[
            pick_in("PEAR-CONF", Quantity::Grams(500)),
            pick_in("APPL-GALA", Quantity::Grams(500)),
            pick_in("OIL-OLIV-1L", Quantity::Pieces(2)),
        ],
        ts("2026-03-03T20:00:00Z"),
    )
    .unwrap();
    assert!(matches!(evt, Some(ShippingEvent::ShipmentPicked { .. })));
    assert_eq!(s.stage.as_str(), "picked");
}

#[test]
fn br_shp_002_row_3_pick_cancelled_after_cutoff_refused() {
    let (cancelled, _) = shipment::cancel_shipment(&base_shipment(), ts("2026-03-03T19:00:00Z"));
    assert_eq!(
        shipment::pick(
            Some(&cancelled),
            &[
                pick_in("PEAR-CONF", Quantity::Grams(500)),
                pick_in("APPL-GALA", Quantity::Grams(500)),
                pick_in("OIL-OLIV-1L", Quantity::Pieces(2)),
            ],
            ts("2026-03-04T07:40:00Z"),
        ),
        Err(PickRefusal::ShipmentNotAwaitingPicking("cancelled"))
    );
}

// --- BR-SHP-003 (3 rows) ---

#[test]
fn br_shp_003_row_1_50g_upper_limit_55g() {
    assert_eq!(
        line("P", "P", SellingMethod::Weighed, Quantity::Grams(50)).upper_weight_limit_grams(),
        Some(55)
    );
}

#[test]
fn br_shp_003_row_2_500g_upper_limit_550g() {
    assert_eq!(
        line("P", "P", SellingMethod::Weighed, Quantity::Grams(500)).upper_weight_limit_grams(),
        Some(550)
    );
}

#[test]
fn br_shp_003_row_3_10000g_upper_limit_11000g() {
    assert_eq!(
        line("P", "P", SellingMethod::Weighed, Quantity::Grams(10_000)).upper_weight_limit_grams(),
        Some(11_000)
    );
}

// --- BR-SHP-004 (3 rows) ---

#[test]
fn br_shp_004_row_1_valid_picked_weights_0_430_500_540_550_allowed() {
    let s1 = shipment::create_shipment(
        "O-W".to_owned(),
        d("2026-03-04"),
        ts("2026-03-03T20:00:00Z"),
        addr(),
        None,
        vec![line(
            "PEAR-CONF",
            "Pears",
            SellingMethod::Weighed,
            Quantity::Grams(500),
        )],
    );
    for g in [0, 430, 500, 540, 550] {
        assert!(
            shipment::pick(
                Some(&s1),
                &[pick_in("PEAR-CONF", Quantity::Grams(g))],
                ts("2026-03-04T07:40:00Z"),
            )
            .is_ok()
        );
    }
}

#[test]
fn br_shp_004_row_2_picked_weight_551g_refused() {
    let s1 = shipment::create_shipment(
        "O-W".to_owned(),
        d("2026-03-04"),
        ts("2026-03-03T20:00:00Z"),
        addr(),
        None,
        vec![line(
            "PEAR-CONF",
            "Pears",
            SellingMethod::Weighed,
            Quantity::Grams(500),
        )],
    );
    assert_eq!(
        shipment::pick(
            Some(&s1),
            &[pick_in("PEAR-CONF", Quantity::Grams(551))],
            ts("2026-03-04T07:40:00Z"),
        ),
        Err(PickRefusal::PickingResultInvalid(vec![
            PickingViolation::WeightOutOfBounds {
                product_code: "PEAR-CONF".to_owned(),
                upper_weight_limit_grams: 550,
            }
        ]))
    );
}

#[test]
fn br_shp_004_row_3_pieces_for_weighed_line_refused() {
    let s1 = shipment::create_shipment(
        "O-W".to_owned(),
        d("2026-03-04"),
        ts("2026-03-03T20:00:00Z"),
        addr(),
        None,
        vec![line(
            "PEAR-CONF",
            "Pears",
            SellingMethod::Weighed,
            Quantity::Grams(500),
        )],
    );
    assert_eq!(
        shipment::pick(
            Some(&s1),
            &[pick_in("PEAR-CONF", Quantity::Pieces(2))],
            ts("2026-03-04T07:40:00Z"),
        ),
        Err(PickRefusal::PickingResultInvalid(vec![
            PickingViolation::WeightRequired {
                product_code: "PEAR-CONF".to_owned(),
                upper_weight_limit_grams: 550,
            }
        ]))
    );
}

// --- BR-SHP-005 (3 rows) ---

#[test]
fn br_shp_005_row_1_valid_picked_pieces_0_1_2_allowed() {
    let s1 = shipment::create_shipment(
        "O-U".to_owned(),
        d("2026-03-04"),
        ts("2026-03-03T20:00:00Z"),
        addr(),
        None,
        vec![line(
            "OIL-OLIV-1L",
            "Olive oil",
            SellingMethod::Unit,
            Quantity::Pieces(2),
        )],
    );
    for p in [0, 1, 2] {
        assert!(
            shipment::pick(
                Some(&s1),
                &[pick_in("OIL-OLIV-1L", Quantity::Pieces(p))],
                ts("2026-03-04T07:40:00Z"),
            )
            .is_ok()
        );
    }
}

#[test]
fn br_shp_005_row_2_picked_pieces_3_exceeds_2_refused() {
    let s1 = shipment::create_shipment(
        "O-U".to_owned(),
        d("2026-03-04"),
        ts("2026-03-03T20:00:00Z"),
        addr(),
        None,
        vec![line(
            "OIL-OLIV-1L",
            "Olive oil",
            SellingMethod::Unit,
            Quantity::Pieces(2),
        )],
    );
    assert_eq!(
        shipment::pick(
            Some(&s1),
            &[pick_in("OIL-OLIV-1L", Quantity::Pieces(3))],
            ts("2026-03-04T07:40:00Z"),
        ),
        Err(PickRefusal::PickingResultInvalid(vec![
            PickingViolation::PieceCountOutOfBounds {
                product_code: "OIL-OLIV-1L".to_owned(),
                requested_pieces: 2,
            }
        ]))
    );
}

#[test]
fn br_shp_005_row_3_grams_for_unit_line_refused() {
    let s1 = shipment::create_shipment(
        "O-U".to_owned(),
        d("2026-03-04"),
        ts("2026-03-03T20:00:00Z"),
        addr(),
        None,
        vec![line(
            "OIL-OLIV-1L",
            "Olive oil",
            SellingMethod::Unit,
            Quantity::Pieces(2),
        )],
    );
    assert_eq!(
        shipment::pick(
            Some(&s1),
            &[pick_in("OIL-OLIV-1L", Quantity::Grams(500))],
            ts("2026-03-04T07:40:00Z"),
        ),
        Err(PickRefusal::PickingResultInvalid(vec![
            PickingViolation::PieceCountRequired {
                product_code: "OIL-OLIV-1L".to_owned(),
                requested_pieces: 2,
            }
        ]))
    );
}

// --- BR-SHP-006 (4 rows) ---

fn two_line_shipment() -> Shipment {
    shipment::create_shipment(
        "O-2L".to_owned(),
        d("2026-03-04"),
        ts("2026-03-03T20:00:00Z"),
        addr(),
        None,
        vec![
            line(
                "PEAR-CONF",
                "Pears",
                SellingMethod::Weighed,
                Quantity::Grams(500),
            ),
            line(
                "APPL-GALA",
                "Apples",
                SellingMethod::Weighed,
                Quantity::Grams(500),
            ),
        ],
    )
}

#[test]
fn br_shp_006_row_1_complete_coverage_allowed() {
    assert!(
        shipment::pick(
            Some(&two_line_shipment()),
            &[
                pick_in("PEAR-CONF", Quantity::Grams(540)),
                pick_in("APPL-GALA", Quantity::Grams(0)),
            ],
            ts("2026-03-04T07:40:00Z"),
        )
        .is_ok()
    );
}

#[test]
fn br_shp_006_row_2_strict_subset_refused() {
    assert_eq!(
        shipment::pick(
            Some(&two_line_shipment()),
            &[pick_in("PEAR-CONF", Quantity::Grams(540))],
            ts("2026-03-04T07:40:00Z"),
        ),
        Err(PickRefusal::PickingResultInvalid(vec![
            PickingViolation::LineNotCovered("APPL-GALA".to_owned())
        ]))
    );
}

#[test]
fn br_shp_006_row_3_duplicate_product_code_refused() {
    assert_eq!(
        shipment::pick(
            Some(&two_line_shipment()),
            &[
                pick_in("PEAR-CONF", Quantity::Grams(540)),
                pick_in("PEAR-CONF", Quantity::Grams(500)),
                pick_in("APPL-GALA", Quantity::Grams(0)),
            ],
            ts("2026-03-04T07:40:00Z"),
        ),
        Err(PickRefusal::PickingResultInvalid(vec![
            PickingViolation::LineRepeated("PEAR-CONF".to_owned())
        ]))
    );
}

#[test]
fn br_shp_006_row_4_extra_product_code_refused() {
    assert_eq!(
        shipment::pick(
            Some(&two_line_shipment()),
            &[
                pick_in("PEAR-CONF", Quantity::Grams(540)),
                pick_in("APPL-GALA", Quantity::Grams(0)),
                pick_in("OIL-OLIV-1L", Quantity::Pieces(1)),
            ],
            ts("2026-03-04T07:40:00Z"),
        ),
        Err(PickRefusal::PickingResultInvalid(vec![
            PickingViolation::LineNotOnShipment("OIL-OLIV-1L".to_owned())
        ]))
    );
}

// --- BR-SHP-007 (2 rows) ---

#[test]
fn br_shp_007_row_1_partial_nonzero_pick_transitions_to_picked() {
    let (s, evt) = shipment::pick(
        Some(&base_shipment()),
        &[
            pick_in("PEAR-CONF", Quantity::Grams(540)),
            pick_in("APPL-GALA", Quantity::Grams(0)),
            pick_in("OIL-OLIV-1L", Quantity::Pieces(2)),
        ],
        ts("2026-03-04T07:40:00Z"),
    )
    .unwrap();
    assert!(matches!(evt, Some(ShippingEvent::ShipmentPicked { .. })));
    assert_eq!(
        s.stage,
        ShipmentStage::Picked {
            picked_at: ts("2026-03-04T07:40:00Z")
        }
    );
}

#[test]
fn br_shp_007_row_2_all_zero_pick_transitions_to_unfulfillable() {
    let (s, evt) = shipment::pick(
        Some(&base_shipment()),
        &[
            pick_in("PEAR-CONF", Quantity::Grams(0)),
            pick_in("APPL-GALA", Quantity::Grams(0)),
            pick_in("OIL-OLIV-1L", Quantity::Pieces(0)),
        ],
        ts("2026-03-04T07:40:00Z"),
    )
    .unwrap();
    assert!(matches!(
        evt,
        Some(ShippingEvent::ShipmentUnfulfillable { .. })
    ));
    assert_eq!(
        s.stage,
        ShipmentStage::Unfulfillable {
            picked_at: ts("2026-03-04T07:40:00Z")
        }
    );
}

// --- BR-SHP-008 (4 rows) ---

#[test]
fn br_shp_008_row_1_dispatch_picked_allowed() {
    let (s, evt) = shipment::dispatch(
        Some(&picked_shipment()),
        "C-1",
        "TRACK-22",
        ts("2026-03-04T08:30:00Z"),
        false,
        ts("2026-03-04T08:30:00Z"),
    )
    .unwrap();
    assert!(evt.is_some());
    assert_eq!(s.stage.as_str(), "dispatched");
}

#[test]
fn br_shp_008_row_2_dispatch_awaiting_picking_refused() {
    assert_eq!(
        shipment::dispatch(
            Some(&base_shipment()),
            "C-1",
            "TRACK-22",
            ts("2026-03-04T08:30:00Z"),
            false,
            ts("2026-03-04T08:30:00Z"),
        ),
        Err(refusal(DispatchRefusal::ShipmentNotPicked(
            "awaiting-picking"
        )))
    );
}

#[test]
fn br_shp_008_row_3_dispatch_cancelled_refused() {
    let (cancelled, _) = shipment::cancel_shipment(&base_shipment(), ts("2026-03-03T19:00:00Z"));
    assert_eq!(
        shipment::dispatch(
            Some(&cancelled),
            "C-1",
            "TRACK-22",
            ts("2026-03-04T08:30:00Z"),
            false,
            ts("2026-03-04T08:30:00Z"),
        ),
        Err(refusal(DispatchRefusal::ShipmentCancelled))
    );
}

#[test]
fn br_shp_008_row_4_dispatch_unfulfillable_refused() {
    let (unf, _) = shipment::pick(
        Some(&base_shipment()),
        &[
            pick_in("PEAR-CONF", Quantity::Grams(0)),
            pick_in("APPL-GALA", Quantity::Grams(0)),
            pick_in("OIL-OLIV-1L", Quantity::Pieces(0)),
        ],
        ts("2026-03-04T07:40:00Z"),
    )
    .unwrap();
    assert_eq!(
        shipment::dispatch(
            Some(&unf),
            "C-1",
            "TRACK-22",
            ts("2026-03-04T08:30:00Z"),
            false,
            ts("2026-03-04T08:30:00Z"),
        ),
        Err(refusal(DispatchRefusal::ShipmentNotPicked("unfulfillable")))
    );
}

// --- BR-SHP-009 (11 rows) ---

#[test]
fn br_shp_009_row_1_valid_tracking_number_allowed() {
    assert!(shipment::is_valid_tracking_number("TRACK-22"));
}

#[test]
fn br_shp_009_row_2_single_code_point_allowed() {
    assert!(shipment::is_valid_tracking_number("A"));
}

#[test]
fn br_shp_009_row_3_64_code_points_63_graphemes_allowed() {
    let s = format!("{}e\u{0301}", "A".repeat(62));
    assert_eq!(s.chars().count(), 64);
    assert!(shipment::is_valid_tracking_number(&s));
}

#[test]
fn br_shp_009_row_4_65_code_points_64_graphemes_refused() {
    let s = format!("{}e\u{0301}", "A".repeat(63));
    assert_eq!(s.chars().count(), 65);
    assert!(!shipment::is_valid_tracking_number(&s));
    assert!(!shipment::is_valid_tracking_number(&"A".repeat(65)));
}

#[test]
fn br_shp_009_row_5_empty_tracking_number_refused() {
    assert!(!shipment::is_valid_tracking_number(""));
    assert_eq!(
        shipment::dispatch(
            Some(&picked_shipment()),
            "C-1",
            "",
            ts("2026-03-04T08:30:00Z"),
            false,
            ts("2026-03-04T08:30:00Z"),
        ),
        Err(refusal(DispatchRefusal::TrackingNumberMalformed))
    );
}

#[test]
fn br_shp_009_row_6_leading_ascii_space_refused() {
    assert!(!shipment::is_valid_tracking_number(" TRACK-22"));
}

#[test]
fn br_shp_009_row_7_trailing_ascii_space_refused() {
    assert!(!shipment::is_valid_tracking_number("TRACK-22 "));
}

#[test]
fn br_shp_009_row_8_leading_trailing_nbsp_refused() {
    assert!(!shipment::is_valid_tracking_number(
        "\u{00A0}TRACK-22\u{00A0}"
    ));
    assert!(!shipment::is_valid_tracking_number("\u{3000}TRACK-22"));
    assert!(!shipment::is_valid_tracking_number("TRACK-22\u{2003}"));
}

#[test]
fn br_shp_009_row_9_c0_control_char_refused() {
    assert!(!shipment::is_valid_tracking_number("TRACK\n22"));
    assert!(!shipment::is_valid_tracking_number("TRACK\t22"));
}

#[test]
fn br_shp_009_row_10_del_control_char_refused() {
    assert!(!shipment::is_valid_tracking_number("TRACK\u{007F}22"));
}

#[test]
fn br_shp_009_row_11_c1_control_char_refused() {
    assert!(!shipment::is_valid_tracking_number("TRACK\u{0085}22"));
}

// --- BR-SHP-010 (5 rows) ---

#[test]
fn br_shp_010_row_1_identical_dispatch_replay_accepted() {
    let s = dispatched_shipment();
    let (s2, evt) = shipment::dispatch(
        Some(&s),
        "C-1",
        "TRACK-22",
        ts("2026-03-04T08:30:00Z"),
        false,
        ts("2026-03-04T08:35:00Z"),
    )
    .unwrap();
    assert!(evt.is_none());
    assert_eq!(s2, s);
}

#[test]
fn br_shp_010_row_2_different_tracking_number_conflict() {
    assert_eq!(
        shipment::dispatch(
            Some(&dispatched_shipment()),
            "C-1",
            "TRACK-23",
            ts("2026-03-04T08:30:00Z"),
            false,
            ts("2026-03-04T08:35:00Z"),
        ),
        Err(refusal(DispatchRefusal::DispatchConflict))
    );
}

#[test]
fn br_shp_010_row_3_different_carrier_conflict() {
    assert_eq!(
        shipment::dispatch(
            Some(&dispatched_shipment()),
            "C-2",
            "TRACK-22",
            ts("2026-03-04T08:30:00Z"),
            false,
            ts("2026-03-04T08:35:00Z"),
        ),
        Err(refusal(DispatchRefusal::DispatchConflict))
    );
}

#[test]
fn br_shp_010_row_4_different_handover_timestamp_conflict() {
    assert_eq!(
        shipment::dispatch(
            Some(&dispatched_shipment()),
            "C-1",
            "TRACK-22",
            ts("2026-03-04T08:45:00Z"),
            false,
            ts("2026-03-04T08:45:00Z"),
        ),
        Err(refusal(DispatchRefusal::DispatchConflict))
    );
}

#[test]
fn br_shp_010_row_5_tracking_number_taken_by_another_shipment_refused() {
    let mut s2 = picked_shipment();
    s2.order_number = "O-1002".to_owned();
    assert_eq!(
        shipment::dispatch(
            Some(&s2),
            "C-1",
            "TRACK-22",
            ts("2026-03-04T08:30:00Z"),
            true,
            ts("2026-03-04T08:30:00Z"),
        ),
        Err(refusal(DispatchRefusal::TrackingNumberTaken))
    );
}

// --- BR-SHP-011 (4 rows) ---

#[test]
fn br_shp_011_row_1_dispatched_to_delivered_allowed() {
    let (s, evt) = shipment::report_delivery_outcome(
        Some(&dispatched_shipment()),
        "C-1",
        DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
        ts("2026-03-04T11:20:00Z"),
    )
    .unwrap();
    assert!(evt.is_some());
    assert_eq!(s.stage.as_str(), "delivered");
}

#[test]
fn br_shp_011_row_2_identical_delivered_replay_accepted() {
    let (del, _) = shipment::report_delivery_outcome(
        Some(&dispatched_shipment()),
        "C-1",
        DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
        ts("2026-03-04T11:20:00Z"),
    )
    .unwrap();
    let (del2, evt) = shipment::report_delivery_outcome(
        Some(&del),
        "C-1",
        DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
        ts("2026-03-04T11:25:00Z"),
    )
    .unwrap();
    assert!(evt.is_none());
    assert_eq!(del2, del);
}

#[test]
fn br_shp_011_row_3_conflicting_outcome_after_delivered_refused() {
    let (del, _) = shipment::report_delivery_outcome(
        Some(&dispatched_shipment()),
        "C-1",
        DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
        ts("2026-03-04T11:20:00Z"),
    )
    .unwrap();
    assert_eq!(
        shipment::report_delivery_outcome(
            Some(&del),
            "C-1",
            DeliveryOutcomeInput::Failed(FailureReason::ParcelLost),
            ts("2026-03-04T11:25:00Z"),
        ),
        Err(DeliveryOutcomeRefusal::DeliveryOutcomeConflict)
    );
}

#[test]
fn br_shp_011_row_4_report_outcome_while_picked_refused() {
    assert_eq!(
        shipment::report_delivery_outcome(
            Some(&picked_shipment()),
            "C-1",
            DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
            ts("2026-03-04T11:20:00Z"),
        ),
        Err(DeliveryOutcomeRefusal::ShipmentNotDispatched("picked"))
    );
}

// --- BR-SHP-012 (4 rows) ---

#[test]
fn br_shp_012_row_1_cancel_awaiting_picking_becomes_cancelled() {
    let (s, esc) = shipment::cancel_shipment(&base_shipment(), ts("2026-03-03T19:00:00Z"));
    assert_eq!(
        s.stage,
        ShipmentStage::Cancelled {
            cancelled_at: ts("2026-03-03T19:00:00Z"),
            prior_picked_at: None,
        }
    );
    assert!(esc.is_none());
}

#[test]
fn br_shp_012_row_2_cancel_picked_becomes_cancelled() {
    let (s, esc) = shipment::cancel_shipment(&picked_shipment(), ts("2026-03-04T07:45:00Z"));
    assert_eq!(
        s.stage,
        ShipmentStage::Cancelled {
            cancelled_at: ts("2026-03-04T07:45:00Z"),
            prior_picked_at: Some(ts("2026-03-04T07:40:00Z")),
        }
    );
    assert!(esc.is_none());
}

#[test]
fn br_shp_012_row_3_cancel_unfulfillable_or_cancelled_preserved() {
    let (unf, _) = shipment::pick(
        Some(&base_shipment()),
        &[
            pick_in("PEAR-CONF", Quantity::Grams(0)),
            pick_in("APPL-GALA", Quantity::Grams(0)),
            pick_in("OIL-OLIV-1L", Quantity::Pieces(0)),
        ],
        ts("2026-03-04T07:40:00Z"),
    )
    .unwrap();
    let (u2, eu) = shipment::cancel_shipment(&unf, ts("2026-03-04T07:45:00Z"));
    assert_eq!(u2.stage, unf.stage);
    assert!(eu.is_none());

    let (c1, _) = shipment::cancel_shipment(&base_shipment(), ts("2026-03-03T19:00:00Z"));
    let (c2, ec) = shipment::cancel_shipment(&c1, ts("2026-03-03T19:05:00Z"));
    assert_eq!(c2.stage, c1.stage);
    assert!(ec.is_none());
}

#[test]
fn br_shp_012_row_4_cancel_post_handover_preserved_and_escalated() {
    let disp = dispatched_shipment();
    let (del, _) = shipment::report_delivery_outcome(
        Some(&disp),
        "C-1",
        DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
        ts("2026-03-04T11:20:00Z"),
    )
    .unwrap();
    let (fail, _) = shipment::report_delivery_outcome(
        Some(&disp),
        "C-1",
        DeliveryOutcomeInput::Failed(FailureReason::ParcelLost),
        ts("2026-03-04T11:20:00Z"),
    )
    .unwrap();

    for s in [disp, del, fail] {
        let (after, esc) = shipment::cancel_shipment(&s, ts("2026-03-04T12:00:00Z"));
        assert_eq!(after.stage, s.stage);
        assert_eq!(esc.unwrap().kind, EscalationKind::CancelledAfterHandover);
    }
}

// --- BR-SHP-013 (5 rows) ---

#[test]
fn br_shp_013_row_1_delivered_at_equals_handover_and_now_allowed() {
    let (s, _) = shipment::report_delivery_outcome(
        Some(&dispatched_shipment()),
        "C-1",
        DeliveryOutcomeInput::Delivered(ts("2026-03-04T08:30:00Z")),
        ts("2026-03-04T08:30:00Z"),
    )
    .unwrap();
    assert!(matches!(s.stage, ShipmentStage::Delivered { .. }));
}

#[test]
fn br_shp_013_row_2_delivered_at_equals_now_after_handover_allowed() {
    let (s, _) = shipment::report_delivery_outcome(
        Some(&dispatched_shipment()),
        "C-1",
        DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
        ts("2026-03-04T11:20:00Z"),
    )
    .unwrap();
    assert!(matches!(s.stage, ShipmentStage::Delivered { .. }));
}

#[test]
fn br_shp_013_row_3_delayed_dispatch_confirmation_allows_delivery_after_handover() {
    let (disp_late, _) = shipment::dispatch(
        Some(&picked_shipment()),
        "C-1",
        "TRACK-LATE",
        ts("2026-03-04T08:30:00Z"),
        false,
        ts("2026-03-04T12:00:00Z"),
    )
    .unwrap();
    let (s, _) = shipment::report_delivery_outcome(
        Some(&disp_late),
        "C-1",
        DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
        ts("2026-03-04T12:05:00Z"),
    )
    .unwrap();
    assert!(matches!(s.stage, ShipmentStage::Delivered { .. }));
}

#[test]
fn br_shp_013_row_4_delivered_before_handover_refused() {
    assert_eq!(
        shipment::report_delivery_outcome(
            Some(&dispatched_shipment()),
            "C-1",
            DeliveryOutcomeInput::Delivered(ts("2026-03-04T08:29:00Z")),
            ts("2026-03-04T11:20:00Z"),
        ),
        Err(DeliveryOutcomeRefusal::DeliveryTimestampOutOfBounds {
            earliest: ts("2026-03-04T08:30:00Z"),
            latest: ts("2026-03-04T11:20:00Z"),
        })
    );
}

#[test]
fn br_shp_013_row_5_delivered_after_now_refused() {
    assert_eq!(
        shipment::report_delivery_outcome(
            Some(&dispatched_shipment()),
            "C-1",
            DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:25:00Z")),
            ts("2026-03-04T11:20:00Z"),
        ),
        Err(DeliveryOutcomeRefusal::DeliveryTimestampOutOfBounds {
            earliest: ts("2026-03-04T08:30:00Z"),
            latest: ts("2026-03-04T11:20:00Z"),
        })
    );
}

// --- BR-SHP-014 (2 rows) ---

#[test]
fn br_shp_014_row_1_dispatching_carrier_allowed() {
    let (s, _) = shipment::report_delivery_outcome(
        Some(&dispatched_shipment()),
        "C-1",
        DeliveryOutcomeInput::Failed(FailureReason::ParcelLost),
        ts("2026-03-04T11:20:00Z"),
    )
    .unwrap();
    assert!(matches!(s.stage, ShipmentStage::DeliveryFailed { .. }));
}

#[test]
fn br_shp_014_row_2_different_carrier_refused() {
    assert_eq!(
        shipment::report_delivery_outcome(
            Some(&dispatched_shipment()),
            "C-2",
            DeliveryOutcomeInput::Delivered(ts("2026-03-04T11:20:00Z")),
            ts("2026-03-04T11:20:00Z"),
        ),
        Err(DeliveryOutcomeRefusal::NotTheDispatchingCarrier)
    );
}

// --- BR-SHP-015 (5 rows) ---

#[test]
fn br_shp_015_row_1_handover_equals_picked_at_and_now_allowed() {
    let (s, _) = shipment::dispatch(
        Some(&picked_shipment()),
        "C-1",
        "TRACK-15-1",
        ts("2026-03-04T07:40:00Z"),
        false,
        ts("2026-03-04T07:40:00Z"),
    )
    .unwrap();
    assert!(matches!(s.stage, ShipmentStage::Dispatched { .. }));
}

#[test]
fn br_shp_015_row_2_handover_equals_now_after_picked_allowed() {
    let (s, _) = shipment::dispatch(
        Some(&picked_shipment()),
        "C-1",
        "TRACK-15-2",
        ts("2026-03-04T08:30:00Z"),
        false,
        ts("2026-03-04T08:30:00Z"),
    )
    .unwrap();
    assert!(matches!(s.stage, ShipmentStage::Dispatched { .. }));
}

#[test]
fn br_shp_015_row_3_delayed_carrier_confirmation_allowed() {
    let (s, _) = shipment::dispatch(
        Some(&picked_shipment()),
        "C-1",
        "TRACK-15-3",
        ts("2026-03-04T08:30:00Z"),
        false,
        ts("2026-03-04T12:00:00Z"),
    )
    .unwrap();
    assert!(matches!(s.stage, ShipmentStage::Dispatched { .. }));
}

#[test]
fn br_shp_015_row_4_handover_before_picked_at_refused() {
    assert_eq!(
        shipment::dispatch(
            Some(&picked_shipment()),
            "C-1",
            "TRACK-15-4",
            ts("2026-03-04T07:39:00Z"),
            false,
            ts("2026-03-04T08:30:00Z"),
        ),
        Err(refusal(DispatchRefusal::HandoverTimestampOutOfBounds {
            earliest: ts("2026-03-04T07:40:00Z"),
            latest: ts("2026-03-04T08:30:00Z"),
        }))
    );
}

#[test]
fn br_shp_015_row_5_handover_after_now_refused() {
    assert_eq!(
        shipment::dispatch(
            Some(&picked_shipment()),
            "C-1",
            "TRACK-15-5",
            ts("2026-03-04T08:35:00Z"),
            false,
            ts("2026-03-04T08:30:00Z"),
        ),
        Err(refusal(DispatchRefusal::HandoverTimestampOutOfBounds {
            earliest: ts("2026-03-04T07:40:00Z"),
            latest: ts("2026-03-04T08:30:00Z"),
        }))
    );
}

// --- shipment_test parity (2 tests) ---

fn sample_two_line() -> Shipment {
    shipment::create_shipment(
        "O-1001".to_owned(),
        d("2026-03-04"),
        ts("2026-03-03T20:00:00Z"),
        addr(),
        None,
        vec![
            line(
                "PEAR-CONF",
                "Pears",
                SellingMethod::Weighed,
                Quantity::Grams(500),
            ),
            line(
                "OIL-OLIV-1L",
                "Olive oil",
                SellingMethod::Unit,
                Quantity::Pieces(2),
            ),
        ],
    )
}

#[test]
fn picking_validation_unfulfillable_and_conflict() {
    let s = sample_two_line();
    let before_co = ts("2026-03-03T19:59:59Z");
    let after_co = ts("2026-03-04T07:40:00Z");

    assert!(shipment::picking_list(std::slice::from_ref(&s), before_co).is_empty());
    assert_eq!(
        shipment::picking_list(std::slice::from_ref(&s), after_co),
        vec![s.clone()]
    );

    let s_mar6 = shipment::create_shipment(
        "O-MAR6".to_owned(),
        d("2026-03-06"),
        ts("2026-03-05T20:00:00Z"),
        s.delivery_address.clone(),
        None,
        s.lines.clone(),
    );
    let s_mar5 = shipment::create_shipment(
        "O-MAR5".to_owned(),
        d("2026-03-05"),
        ts("2026-03-04T20:00:00Z"),
        s.delivery_address.clone(),
        None,
        s.lines.clone(),
    );
    let s_mar3 = shipment::create_shipment(
        "O-MAR3".to_owned(),
        d("2026-03-03"),
        ts("2026-03-02T20:00:00Z"),
        s.delivery_address.clone(),
        None,
        s.lines.clone(),
    );
    let ordered = shipment::picking_list(
        &[s_mar6, s_mar5.clone(), s.clone(), s_mar3.clone()],
        ts("2026-03-05T07:00:00Z"),
    );
    let ordered_ids: Vec<&str> = ordered.iter().map(|x| x.order_number.as_str()).collect();
    assert_eq!(ordered_ids, vec!["O-MAR3", "O-1001", "O-MAR5"]);

    for blank in ["   ", "\u{00A0}"] {
        assert_eq!(
            shipment::pick(Some(&s), &[pick_in(blank, Quantity::Grams(500))], after_co,),
            Err(PickRefusal::PickingResultUnreadable(vec![
                PickingProblem::ProductCodeBlank { line_position: 1 }
            ]))
        );
    }

    assert_eq!(
        shipment::pick(
            Some(&s),
            &[
                pick_in("PEAR-CONF", Quantity::Grams(500)),
                pick_in("OIL-OLIV-1L", Quantity::Pieces(2)),
            ],
            before_co,
        ),
        Err(PickRefusal::OrderCutOffNotReached(s.order_cut_off))
    );

    assert_eq!(
        shipment::pick(
            Some(&s),
            &[
                pick_in("PEAR-CONF", Quantity::Grams(551)),
                pick_in("PEAR-CONF", Quantity::Grams(500)),
                pick_in("EXTRA", Quantity::Pieces(1)),
            ],
            after_co,
        ),
        Err(PickRefusal::PickingResultInvalid(vec![
            PickingViolation::WeightOutOfBounds {
                product_code: "PEAR-CONF".to_owned(),
                upper_weight_limit_grams: 550,
            },
            PickingViolation::LineRepeated("PEAR-CONF".to_owned()),
            PickingViolation::LineNotOnShipment("EXTRA".to_owned()),
            PickingViolation::LineNotCovered("OIL-OLIV-1L".to_owned()),
        ]))
    );

    assert_eq!(
        shipment::pick(
            Some(&s),
            &[
                pick_in("PEAR-CONF", Quantity::Pieces(1)),
                pick_in("OIL-OLIV-1L", Quantity::Grams(100)),
            ],
            after_co,
        ),
        Err(PickRefusal::PickingResultInvalid(vec![
            PickingViolation::WeightRequired {
                product_code: "PEAR-CONF".to_owned(),
                upper_weight_limit_grams: 550,
            },
            PickingViolation::PieceCountRequired {
                product_code: "OIL-OLIV-1L".to_owned(),
                requested_pieces: 2,
            },
        ]))
    );

    assert_eq!(
        shipment::pick(
            Some(&s),
            &[
                pick_in("PEAR-CONF", Quantity::Grams(540)),
                pick_in("OIL-OLIV-1L", Quantity::Pieces(3)),
            ],
            after_co,
        ),
        Err(PickRefusal::PickingResultInvalid(vec![
            PickingViolation::PieceCountOutOfBounds {
                product_code: "OIL-OLIV-1L".to_owned(),
                requested_pieces: 2,
            }
        ]))
    );

    let (unfulf, _) = shipment::pick(
        Some(&s),
        &[
            pick_in("PEAR-CONF", Quantity::Grams(0)),
            pick_in("OIL-OLIV-1L", Quantity::Pieces(0)),
        ],
        after_co,
    )
    .unwrap();
    assert_eq!(
        unfulf.stage,
        ShipmentStage::Unfulfillable {
            picked_at: after_co
        }
    );

    let good = [
        pick_in("PEAR-CONF", Quantity::Grams(540)),
        pick_in("OIL-OLIV-1L", Quantity::Pieces(2)),
    ];
    let (picked, evt) = shipment::pick(Some(&s), &good, after_co).unwrap();
    assert!(evt.is_some());
    let (_, replay_evt) = shipment::pick(Some(&picked), &good, after_co).unwrap();
    assert!(replay_evt.is_none());
    assert_eq!(
        shipment::pick(
            Some(&picked),
            &[
                pick_in("PEAR-CONF", Quantity::Grams(500)),
                pick_in("OIL-OLIV-1L", Quantity::Pieces(2)),
            ],
            after_co,
        ),
        Err(PickRefusal::PickingConflict)
    );
}

#[test]
fn dispatch_delivery_and_cancellation_escalation() {
    let s = sample_two_line();
    let t_pick = ts("2026-03-04T07:40:00Z");
    let t_handover = ts("2026-03-04T08:30:00Z");
    let t_deliver = ts("2026-03-04T11:20:00Z");

    assert!(!shipment::is_valid_tracking_number(""));
    assert!(!shipment::is_valid_tracking_number(" TRACK-1"));
    assert!(!shipment::is_valid_tracking_number("TRACK-1 "));
    assert!(shipment::is_valid_tracking_number("TRACK-22"));

    assert_eq!(
        shipment::dispatch(Some(&s), "C-1", " BAD ", t_handover, false, t_handover),
        Err(refusal(DispatchRefusal::TrackingNumberMalformed))
    );
    assert_eq!(
        shipment::dispatch(Some(&s), "C-1", "TRACK-22", t_handover, false, t_handover),
        Err(refusal(DispatchRefusal::ShipmentNotPicked(
            "awaiting-picking"
        )))
    );

    let (picked, _) = shipment::pick(
        Some(&s),
        &[
            pick_in("PEAR-CONF", Quantity::Grams(540)),
            pick_in("OIL-OLIV-1L", Quantity::Pieces(2)),
        ],
        t_pick,
    )
    .unwrap();

    let t_early = ts("2026-03-04T07:39:59Z");
    assert_eq!(
        shipment::dispatch(Some(&picked), "C-1", "TRACK-22", t_early, false, t_handover),
        Err(refusal(DispatchRefusal::HandoverTimestampOutOfBounds {
            earliest: t_pick,
            latest: t_handover,
        }))
    );

    assert_eq!(
        shipment::dispatch(
            Some(&picked),
            "C-1",
            "TRACK-22",
            t_handover,
            true,
            t_handover
        ),
        Err(refusal(DispatchRefusal::TrackingNumberTaken))
    );

    let (cancelled_picked, esc_none) = shipment::cancel_shipment(&picked, t_handover);
    assert!(esc_none.is_none());
    let err = shipment::dispatch(
        Some(&cancelled_picked),
        "C-1",
        "TRACK-22",
        t_handover,
        false,
        t_handover,
    )
    .unwrap_err();
    assert_eq!(err.refusal, DispatchRefusal::ShipmentCancelled);
    assert_eq!(
        err.escalation.unwrap().kind,
        EscalationKind::CollectedAfterCancellation
    );

    let (dispatched, evt) = shipment::dispatch(
        Some(&picked),
        "C-1",
        "TRACK-22",
        t_handover,
        false,
        t_handover,
    )
    .unwrap();
    assert!(evt.is_some());
    let (_, replay_evt) = shipment::dispatch(
        Some(&dispatched),
        "C-1",
        "TRACK-22",
        t_handover,
        true,
        t_handover,
    )
    .unwrap();
    assert!(replay_evt.is_none());
    assert_eq!(
        shipment::dispatch(
            Some(&dispatched),
            "C-1",
            "TRACK-99",
            t_handover,
            false,
            t_handover
        ),
        Err(refusal(DispatchRefusal::DispatchConflict))
    );
    let (_, post_esc) = shipment::cancel_shipment(&dispatched, t_deliver);
    assert_eq!(
        post_esc.unwrap().kind,
        EscalationKind::CancelledAfterHandover
    );

    assert_eq!(
        shipment::parse_delivery_outcome("bogus", None, None),
        Err(DeliveryOutcomeRefusal::DeliveryOutcomeUnknown)
    );
    assert_eq!(
        shipment::parse_delivery_outcome("delivered", None, None),
        Err(DeliveryOutcomeRefusal::DeliveryTimestampMissing)
    );
    assert_eq!(
        shipment::parse_delivery_outcome("failed", None, None),
        Err(DeliveryOutcomeRefusal::FailureReasonUnknown)
    );
    assert_eq!(
        shipment::parse_delivery_outcome("failed", None, Some("bad")),
        Err(DeliveryOutcomeRefusal::FailureReasonUnknown)
    );

    assert_eq!(
        shipment::report_delivery_outcome(
            Some(&picked),
            "C-1",
            DeliveryOutcomeInput::Delivered(t_deliver),
            t_deliver,
        ),
        Err(DeliveryOutcomeRefusal::ShipmentNotDispatched("picked"))
    );
    assert_eq!(
        shipment::report_delivery_outcome(
            Some(&dispatched),
            "C-OTHER",
            DeliveryOutcomeInput::Delivered(t_deliver),
            t_deliver,
        ),
        Err(DeliveryOutcomeRefusal::NotTheDispatchingCarrier)
    );
    assert_eq!(
        shipment::report_delivery_outcome(
            Some(&dispatched),
            "C-1",
            DeliveryOutcomeInput::Delivered(t_pick),
            t_deliver,
        ),
        Err(DeliveryOutcomeRefusal::DeliveryTimestampOutOfBounds {
            earliest: t_handover,
            latest: t_deliver,
        })
    );

    let (delivered, evt) = shipment::report_delivery_outcome(
        Some(&dispatched),
        "C-1",
        DeliveryOutcomeInput::Delivered(t_deliver),
        t_deliver,
    )
    .unwrap();
    assert!(evt.is_some());
    let (_, replay_evt) = shipment::report_delivery_outcome(
        Some(&delivered),
        "C-1",
        DeliveryOutcomeInput::Delivered(t_deliver),
        t_deliver,
    )
    .unwrap();
    assert!(replay_evt.is_none());
    assert_eq!(
        shipment::report_delivery_outcome(
            Some(&delivered),
            "C-1",
            DeliveryOutcomeInput::Failed(FailureReason::ParcelLost),
            t_deliver,
        ),
        Err(DeliveryOutcomeRefusal::DeliveryOutcomeConflict)
    );
}

#[test]
fn shipment_preserves_optional_delivery_note_in_picking_list() {
    let lines = vec![line(
        "OIL-OLIV-1L",
        "Olive oil",
        SellingMethod::Unit,
        Quantity::Pieces(2),
    )];
    let with_note = shipment::create_shipment(
        "O-2001".to_owned(),
        d("2026-03-04"),
        ts("2026-03-03T20:00:00Z"),
        addr(),
        Some("Leave by the back gate".to_owned()),
        lines.clone(),
    );
    let without_note = shipment::create_shipment(
        "O-2002".to_owned(),
        d("2026-03-04"),
        ts("2026-03-03T20:00:00Z"),
        addr(),
        None,
        lines,
    );
    assert_eq!(
        with_note.delivery_note.as_deref(),
        Some("Leave by the back gate")
    );
    assert_eq!(without_note.delivery_note, None);

    let eligible = shipment::picking_list(
        &[without_note.clone(), with_note.clone()],
        ts("2026-03-04T07:40:00Z"),
    );
    assert_eq!(eligible, vec![with_note, without_note]);
}

// --- Additional regression guards (clock truncation & UC-007 3d escalation predicates) ---

#[test]
fn same_second_pick_and_dispatch_succeeds_with_second_truncated_system_clock() {
    let clk = SystemClock;
    let pick_now = clk.now();
    assert_eq!(pick_now.nanosecond(), 0);

    // Cut-off well in the past so picking is eligible immediately
    let s = shipment::create_shipment(
        "O-CLOCK".to_owned(),
        d("2020-01-02"),
        ts("2020-01-01T20:00:00Z"),
        addr(),
        None,
        vec![line(
            "PEAR-CONF",
            "Pears",
            SellingMethod::Weighed,
            Quantity::Grams(500),
        )],
    );
    let (picked, _) = shipment::pick(
        Some(&s),
        &[pick_in("PEAR-CONF", Quantity::Grams(500))],
        pick_now,
    )
    .unwrap();

    // Wire RFC3339 format drops subseconds; with second-truncated clock, handed_over_at == pick_now
    // round-trips cleanly without falling before picked_at!
    let wire_handover = clock::parse_rfc3339_utc(&clock::format_rfc3339_utc(pick_now)).unwrap();
    let dispatch_now = clk.now();
    assert_eq!(dispatch_now.nanosecond(), 0);
    let (dispatched, _) = shipment::dispatch(
        Some(&picked),
        "C-1",
        "TRACK-SAME-SEC",
        wire_handover,
        false,
        dispatch_now,
    )
    .unwrap();
    assert_eq!(dispatched.stage.as_str(), "dispatched");
}

#[test]
fn uc007_3d_cancelled_after_pick_escalates_only_within_bounds_and_with_free_tracking_number() {
    let t_pick = ts("2026-03-04T07:40:00Z");
    let t_cancel = ts("2026-03-04T07:45:00Z");
    let t_now = ts("2026-03-04T08:30:00Z");
    let (cancelled_picked, _) = shipment::cancel_shipment(&picked_shipment(), t_cancel);

    // Valid handover in [picked_at, now] and free tracking number -> escalates CollectedAfterCancellation
    let valid_err = shipment::dispatch(
        Some(&cancelled_picked),
        "C-1",
        "TRACK-OK",
        ts("2026-03-04T08:00:00Z"),
        false,
        t_now,
    )
    .unwrap_err();
    assert_eq!(valid_err.refusal, DispatchRefusal::ShipmentCancelled);
    assert_eq!(
        valid_err.escalation.unwrap().kind,
        EscalationKind::CollectedAfterCancellation
    );

    // Handover before picked_at -> ShipmentCancelled WITHOUT escalation
    let before_pick = shipment::dispatch(
        Some(&cancelled_picked),
        "C-1",
        "TRACK-EARLY",
        ts("2026-03-04T07:39:59Z"),
        false,
        t_now,
    )
    .unwrap_err();
    assert_eq!(before_pick.refusal, DispatchRefusal::ShipmentCancelled);
    assert!(before_pick.escalation.is_none());

    // Handover in the future (> now) -> ShipmentCancelled WITHOUT escalation
    let after_now = shipment::dispatch(
        Some(&cancelled_picked),
        "C-1",
        "TRACK-FUTURE",
        ts("2026-03-04T08:30:01Z"),
        false,
        t_now,
    )
    .unwrap_err();
    assert_eq!(after_now.refusal, DispatchRefusal::ShipmentCancelled);
    assert!(after_now.escalation.is_none());

    // Tracking number already taken by another shipment -> ShipmentCancelled WITHOUT escalation
    let taken_err = shipment::dispatch(
        Some(&cancelled_picked),
        "C-1",
        "TRACK-TAKEN",
        t_pick,
        true,
        t_now,
    )
    .unwrap_err();
    assert_eq!(taken_err.refusal, DispatchRefusal::ShipmentCancelled);
    assert!(taken_err.escalation.is_none());
}

#[test]
fn repeated_delivery_failed_handles_same_reason_conflict_and_other_carrier() {
    let t_fail = ts("2026-03-04T11:20:00Z");
    let t_retry = ts("2026-03-04T11:25:00Z");

    let (failed, evt) = shipment::report_delivery_outcome(
        Some(&dispatched_shipment()),
        "C-1",
        DeliveryOutcomeInput::Failed(FailureReason::ParcelLost),
        t_fail,
    )
    .unwrap();
    assert!(evt.is_some());

    // 1. Same carrier + same failure reason -> idempotent no-op (no second event)
    let (replayed, replay_evt) = shipment::report_delivery_outcome(
        Some(&failed),
        "C-1",
        DeliveryOutcomeInput::Failed(FailureReason::ParcelLost),
        t_retry,
    )
    .unwrap();
    assert_eq!(replayed, failed);
    assert!(replay_evt.is_none());

    // 2. Same carrier + different failure reason -> DeliveryOutcomeConflict
    assert_eq!(
        shipment::report_delivery_outcome(
            Some(&failed),
            "C-1",
            DeliveryOutcomeInput::Failed(FailureReason::ParcelDamaged),
            t_retry,
        ),
        Err(DeliveryOutcomeRefusal::DeliveryOutcomeConflict)
    );

    // 3. Different carrier -> NotTheDispatchingCarrier
    assert_eq!(
        shipment::report_delivery_outcome(
            Some(&failed),
            "C-2",
            DeliveryOutcomeInput::Failed(FailureReason::ParcelLost),
            t_retry,
        ),
        Err(DeliveryOutcomeRefusal::NotTheDispatchingCarrier)
    );
}

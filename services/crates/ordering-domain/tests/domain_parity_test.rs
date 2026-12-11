//! Exhaustive domain rule and invariant unit tests covering every KB `# Examples` row (BR-ORD-001..BR-ORD-027),
//! plus second-truncated clock history ordering verification.
//! @implements BR-ORD-001, BR-ORD-002, BR-ORD-003, BR-ORD-004, BR-ORD-005, BR-ORD-006, BR-ORD-007, BR-ORD-008, BR-ORD-009, BR-ORD-010, BR-ORD-011, BR-ORD-012, BR-ORD-013, BR-ORD-014, BR-ORD-015, BR-ORD-016, BR-ORD-017, BR-ORD-018, BR-ORD-019, BR-ORD-020, BR-ORD-021, BR-ORD-022, BR-ORD-023, BR-ORD-024, BR-ORD-025, BR-ORD-026, BR-ORD-027, BR-GEN-002, FR-GEN-012, FR-GEN-013

use std::collections::HashMap;

use chrono::{DateTime, Duration, NaiveDate, Timelike, Utc};
use clock::{Clock, SystemClock};
use ordering_domain::catalogue::{self, CatalogueRefusal};
use ordering_domain::order::{
    self, CancelRefusal, LineRefundRefusal, Order, OrderLineInput, OrderStage, OrderingEvent,
    PlacementRefusal, PlacementViolation,
};
use ordering_domain::pricing;
use ordering_domain::types::{
    self, CancellationReason, DeliveryAddress, FailureReason, OfferStatus, PickedQuantity, Product,
    RefundStage, RequestedQuantity, SellingMethod,
};

fn ts(s: &str) -> DateTime<Utc> {
    clock::parse_rfc3339_utc(s).unwrap()
}

fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn valid_addr() -> DeliveryAddress {
    DeliveryAddress {
        recipient_name: "Ada Lovelace".to_owned(),
        street_and_number: "12 High St".to_owned(),
        city: "London".to_owned(),
        postcode: "SW1A 1AA".to_owned(),
    }
}

fn prod(code: &str, name: &str, method: SellingMethod, price: i64, status: OfferStatus) -> Product {
    Product {
        code: code.to_owned(),
        version: 1,
        name: name.to_owned(),
        selling_method: method,
        price_cents: price,
        offer_status: status,
    }
}

fn line_in(code: &str, qty: RequestedQuantity) -> OrderLineInput {
    OrderLineInput {
        product_code: code.to_owned(),
        requested_quantity: qty,
    }
}

fn base_catalogue() -> HashMap<String, Product> {
    HashMap::from([
        (
            "PEAR-CONF".to_owned(),
            prod(
                "PEAR-CONF",
                "Conference pears",
                SellingMethod::Weighed,
                201,
                OfferStatus::OnOffer,
            ),
        ),
        (
            "APPL-GALA".to_owned(),
            prod(
                "APPL-GALA",
                "Gala apples",
                SellingMethod::Weighed,
                201,
                OfferStatus::OnOffer,
            ),
        ),
        (
            "OIL-OLIV-1L".to_owned(),
            prod(
                "OIL-OLIV-1L",
                "Olive oil",
                SellingMethod::Unit,
                890,
                OfferStatus::OnOffer,
            ),
        ),
        (
            "TRUF-GOLD".to_owned(),
            prod(
                "TRUF-GOLD",
                "Truffles",
                SellingMethod::Unit,
                450,
                OfferStatus::OnOffer,
            ),
        ),
        (
            "ITEM-1500".to_owned(),
            prod(
                "ITEM-1500",
                "Item 15.00",
                SellingMethod::Unit,
                1500,
                OfferStatus::OnOffer,
            ),
        ),
        (
            "ITEM-1499".to_owned(),
            prod(
                "ITEM-1499",
                "Item 14.99",
                SellingMethod::Unit,
                1499,
                OfferStatus::OnOffer,
            ),
        ),
    ])
}

fn placed_worked_order() -> Order {
    order::place(
        "O-1001".to_owned(),
        "CUST-1".to_owned(),
        "ada@example.com".to_owned(),
        d("2026-03-04"),
        valid_addr(),
        None,
        &[
            line_in("PEAR-CONF", RequestedQuantity::Grams(500)),
            line_in("APPL-GALA", RequestedQuantity::Grams(500)),
            line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(2)),
        ],
        &base_catalogue(),
        ts("2026-03-02T10:15:00Z"),
    )
    .unwrap()
    .0
}

fn confirmed_worked_order() -> Order {
    order::confirm(&placed_worked_order(), 2491, ts("2026-03-02T10:17:00Z")).0
}

fn finalized_worked_order() -> Order {
    order::finalize_total(
        &confirmed_worked_order(),
        &HashMap::from([
            ("PEAR-CONF".to_owned(), PickedQuantity::Grams(540)),
            ("APPL-GALA".to_owned(), PickedQuantity::Grams(0)),
            ("OIL-OLIV-1L".to_owned(), PickedQuantity::Pieces(2)),
        ]),
        ts("2026-03-04T07:40:00Z"),
    )
    .0
}

fn dispatched_worked_order() -> Order {
    order::record_dispatch(
        &finalized_worked_order(),
        "C-1".to_owned(),
        "TRACK-22".to_owned(),
        ts("2026-03-04T08:30:00Z"),
        ts("2026-03-04T08:30:00Z"),
    )
}

fn delivered_four_line_order() -> Order {
    let (ord, _) = order::place(
        "O-1001".to_owned(),
        "CUST-1".to_owned(),
        "ada@example.com".to_owned(),
        d("2026-03-04"),
        valid_addr(),
        None,
        &[
            line_in("PEAR-CONF", RequestedQuantity::Grams(500)),
            line_in("APPL-GALA", RequestedQuantity::Grams(500)),
            line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(2)),
            line_in("TRUF-GOLD", RequestedQuantity::Pieces(1)),
        ],
        &base_catalogue(),
        ts("2026-03-02T10:15:00Z"),
    )
    .unwrap();
    let (conf, _) = order::confirm(&ord, 2941, ts("2026-03-02T10:17:00Z"));
    let (fin, _) = order::finalize_total(
        &conf,
        &HashMap::from([
            ("PEAR-CONF".to_owned(), PickedQuantity::Grams(540)),
            ("APPL-GALA".to_owned(), PickedQuantity::Grams(0)),
            ("OIL-OLIV-1L".to_owned(), PickedQuantity::Pieces(2)),
            ("TRUF-GOLD".to_owned(), PickedQuantity::Pieces(1)),
        ]),
        ts("2026-03-04T07:40:00Z"),
    );
    let disp = order::record_dispatch(
        &fin,
        "C-1".to_owned(),
        "TRACK-22".to_owned(),
        ts("2026-03-04T08:30:00Z"),
        ts("2026-03-04T08:30:00Z"),
    );
    order::record_delivery(
        &disp,
        ts("2026-03-04T11:20:00Z"),
        ts("2026-03-04T11:20:00Z"),
    )
}

// --- BR-ORD-001 (4 rows) ---

#[test]
fn br_ord_001_row_1_price_1_cent_allowed() {
    let p = catalogue::add_product(None, "P-1", "Penny", "unit", 1).unwrap();
    assert_eq!(p.price_cents, 1);
}

#[test]
fn br_ord_001_row_2_price_201_cents_allowed() {
    let p = catalogue::add_product(None, "PEAR-CONF", "Pears", "weighed", 201).unwrap();
    assert_eq!(p.price_cents, 201);
}

#[test]
fn br_ord_001_row_3_price_0_cents_refused() {
    assert_eq!(
        catalogue::add_product(None, "P-0", "Zero", "unit", 0),
        Err(CatalogueRefusal::ProductPriceBelowOneCent)
    );
}

#[test]
fn br_ord_001_row_4_price_negative_100_cents_refused() {
    assert_eq!(
        catalogue::add_product(None, "P-NEG", "Neg", "unit", -100),
        Err(CatalogueRefusal::ProductPriceBelowOneCent)
    );
}

// --- BR-ORD-002 (3 rows) ---

#[test]
fn br_ord_002_row_1_one_line_allowed() {
    assert!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            None,
            &[line_in("ITEM-1500", RequestedQuantity::Pieces(1))],
            &base_catalogue(),
            ts("2026-03-02T10:15:00Z"),
        )
        .is_ok()
    );
}

#[test]
fn br_ord_002_row_2_three_lines_allowed() {
    assert_eq!(placed_worked_order().lines.len(), 3);
}

#[test]
fn br_ord_002_row_3_zero_lines_refused() {
    assert_eq!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            None,
            &[],
            &base_catalogue(),
            ts("2026-03-02T10:15:00Z"),
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::NoOrderLine
        ]))
    );
}

// --- BR-ORD-003 (2 rows) ---

#[test]
fn br_ord_003_row_1_distinct_codes_allowed() {
    assert_eq!(placed_worked_order().lines.len(), 3);
}

#[test]
fn br_ord_003_row_2_duplicate_code_refused() {
    assert_eq!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            None,
            &[
                line_in("PEAR-CONF", RequestedQuantity::Grams(500)),
                line_in("PEAR-CONF", RequestedQuantity::Grams(500)),
            ],
            &base_catalogue(),
            ts("2026-03-02T10:15:00Z"),
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::ProductRepeated("PEAR-CONF".to_owned())
        ]))
    );
}

// --- BR-ORD-004 (3 rows) ---

#[test]
fn br_ord_004_row_1_on_offer_product_allowed() {
    assert!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            None,
            &[
                line_in("PEAR-CONF", RequestedQuantity::Grams(500)),
                line_in("ITEM-1500", RequestedQuantity::Pieces(1)),
            ],
            &base_catalogue(),
            ts("2026-03-02T10:15:00Z"),
        )
        .is_ok()
    );
}

#[test]
fn br_ord_004_row_2_withdrawn_product_refused() {
    let mut cat = base_catalogue();
    cat.insert(
        "PEAR-CONF".to_owned(),
        prod(
            "PEAR-CONF",
            "Pears",
            SellingMethod::Weighed,
            201,
            OfferStatus::Withdrawn,
        ),
    );
    assert_eq!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            None,
            &[line_in("PEAR-CONF", RequestedQuantity::Grams(500))],
            &cat,
            ts("2026-03-02T10:15:00Z"),
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::ProductNotOnOffer("PEAR-CONF".to_owned())
        ]))
    );
}

#[test]
fn br_ord_004_row_3_unregistered_product_refused() {
    assert_eq!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            None,
            &[line_in("FIG-FRESH", RequestedQuantity::Grams(500))],
            &base_catalogue(),
            ts("2026-03-02T10:15:00Z"),
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::ProductNotOnOffer("FIG-FRESH".to_owned())
        ]))
    );
}

// --- BR-ORD-005 (4 rows) ---

#[test]
fn br_ord_005_row_1_valid_weights_50_500_10000_allowed() {
    assert!(types::is_valid_requested_weight(50));
    assert!(types::is_valid_requested_weight(500));
    assert!(types::is_valid_requested_weight(10_000));
}

#[test]
fn br_ord_005_row_2_weights_0_and_25_refused() {
    assert!(!types::is_valid_requested_weight(0));
    assert!(!types::is_valid_requested_weight(25));
}

#[test]
fn br_ord_005_row_3_non_multiple_520g_refused() {
    assert!(!types::is_valid_requested_weight(520));
    assert_eq!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            None,
            &[line_in("PEAR-CONF", RequestedQuantity::Grams(520))],
            &base_catalogue(),
            ts("2026-03-02T10:15:00Z"),
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::WeightOutOfBounds("PEAR-CONF".to_owned())
        ]))
    );
}

#[test]
fn br_ord_005_row_4_above_max_10050g_refused() {
    assert!(!types::is_valid_requested_weight(10_050));
}

// --- BR-ORD-006 (3 rows) ---

#[test]
fn br_ord_006_row_1_pieces_1_2_50_allowed() {
    assert!(types::is_valid_requested_pieces(1));
    assert!(types::is_valid_requested_pieces(2));
    assert!(types::is_valid_requested_pieces(50));
}

#[test]
fn br_ord_006_row_2_zero_pieces_refused() {
    assert!(!types::is_valid_requested_pieces(0));
    assert_eq!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            None,
            &[line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(0))],
            &base_catalogue(),
            ts("2026-03-02T10:15:00Z"),
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::PieceCountOutOfBounds("OIL-OLIV-1L".to_owned())
        ]))
    );
}

#[test]
fn br_ord_006_row_3_51_pieces_refused() {
    assert!(!types::is_valid_requested_pieces(51));
}

// --- BR-ORD-007 (2 rows) ---

#[test]
fn br_ord_007_row_1_wed_4_mar_cutoff_tue_3_mar_2000() {
    assert_eq!(
        pricing::order_cut_off(d("2026-03-04")),
        ts("2026-03-03T20:00:00Z")
    );
}

#[test]
fn br_ord_007_row_2_mon_9_mar_cutoff_sun_8_mar_2000() {
    assert_eq!(
        pricing::order_cut_off(d("2026-03-09")),
        ts("2026-03-08T20:00:00Z")
    );
}

// --- BR-ORD-008 (4 rows) ---

#[test]
fn br_ord_008_row_1_tue_1959_for_wed_4_mar_allowed() {
    assert!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            None,
            &[line_in("ITEM-1500", RequestedQuantity::Pieces(1))],
            &base_catalogue(),
            ts("2026-03-03T19:59:00Z"),
        )
        .is_ok()
    );
}

#[test]
fn br_ord_008_row_2_tue_2000_for_wed_4_mar_refused() {
    assert_eq!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            None,
            &[line_in("ITEM-1500", RequestedQuantity::Pieces(1))],
            &base_catalogue(),
            ts("2026-03-03T20:00:00Z"),
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::OrderCutOffReached(ts("2026-03-03T20:00:00Z"))
        ]))
    );
}

#[test]
fn br_ord_008_row_3_tue_1000_for_same_day_tue_3_mar_refused() {
    assert_eq!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-03"),
            valid_addr(),
            None,
            &[line_in("ITEM-1500", RequestedQuantity::Pieces(1))],
            &base_catalogue(),
            ts("2026-03-03T10:00:00Z"),
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::OrderCutOffReached(ts("2026-03-02T20:00:00Z"))
        ]))
    );
}

#[test]
fn br_ord_008_row_4_tue_2030_for_thu_5_mar_allowed() {
    assert!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-05"),
            valid_addr(),
            None,
            &[line_in("ITEM-1500", RequestedQuantity::Pieces(1))],
            &base_catalogue(),
            ts("2026-03-03T20:30:00Z"),
        )
        .is_ok()
    );
}

// --- BR-ORD-009 (2 rows) ---

#[test]
fn br_ord_009_row_1_later_price_increase_preserves_agreed_201() {
    let ord = finalized_worked_order();
    assert_eq!(ord.lines[0].agreed_price_cents, 201);
    assert_eq!(ord.lines[0].final_amount_cents, Some(109));
}

#[test]
fn br_ord_009_row_2_later_price_decrease_preserves_agreed_201() {
    let ord = confirmed_worked_order();
    assert_eq!(ord.lines[0].agreed_price_cents, 201);
    let (fin, _) = order::finalize_total(
        &ord,
        &HashMap::from([
            ("PEAR-CONF".to_owned(), PickedQuantity::Grams(500)),
            ("APPL-GALA".to_owned(), PickedQuantity::Grams(500)),
            ("OIL-OLIV-1L".to_owned(), PickedQuantity::Pieces(2)),
        ]),
        ts("2026-03-04T07:40:00Z"),
    );
    assert_eq!(fin.lines[0].agreed_price_cents, 201);
    assert_eq!(fin.lines[0].final_amount_cents, Some(101));
}

// --- BR-ORD-010 (4 rows) ---

#[test]
fn br_ord_010_row_1_201_per_kg_500g_is_100_5_cents() {
    assert_eq!(
        pricing::exact_requested_millicents(201, RequestedQuantity::Grams(500)),
        100_500
    );
}

#[test]
fn br_ord_010_row_2_201_per_kg_540g_is_108_54_cents() {
    assert_eq!(
        pricing::exact_picked_millicents(201, PickedQuantity::Grams(540)),
        108_540
    );
}

#[test]
fn br_ord_010_row_3_201_per_kg_0g_is_0_cents() {
    assert_eq!(
        pricing::exact_picked_millicents(201, PickedQuantity::Grams(0)),
        0
    );
}

#[test]
fn br_ord_010_row_4_890_per_piece_2_pieces_is_1780_cents() {
    assert_eq!(
        pricing::exact_requested_millicents(890, RequestedQuantity::Pieces(2)),
        1_780_000
    );
}

// --- BR-ORD-011 (5 rows) ---

#[test]
fn br_ord_011_row_1_sum_1981_rounds_to_1981() {
    assert_eq!(
        pricing::round_half_up_cents(100_500 + 100_500 + 1_780_000),
        1981
    );
}

#[test]
fn br_ord_011_row_2_sum_2001_1_rounds_to_2001() {
    assert_eq!(
        pricing::round_half_up_cents(110_550 + 110_550 + 1_780_000),
        2001
    );
}

#[test]
fn br_ord_011_row_3_sum_1888_54_rounds_to_1889() {
    let sum: i128 = [108_540, 0, 1_780_000].into_iter().sum();
    assert_eq!(pricing::round_half_up_cents(sum), 1889);
}

#[test]
fn br_ord_011_row_4_sum_100_5_half_up_to_101() {
    assert_eq!(pricing::round_half_up_cents(100_500), 101);
}

#[test]
fn br_ord_011_row_5_sum_0_001_rounds_to_0() {
    assert_eq!(pricing::round_half_up_cents(1), 0);
}

// --- BR-ORD-012 (3 rows) ---

#[test]
fn br_ord_012_row_1_hamilton_tie_break_by_position_101_100_1780() {
    assert_eq!(
        pricing::allocate_line_amounts(&[100_500, 100_500, 1_780_000]),
        (1981, vec![101, 100, 1780])
    );
}

#[test]
fn br_ord_012_row_2_hamilton_108_54_0_1780_allocates_109_0_1780() {
    assert_eq!(
        pricing::allocate_line_amounts(&[108_540, 0, 1_780_000]),
        (1889, vec![109, 0, 1780])
    );
}

#[test]
fn br_ord_012_row_3_hamilton_three_way_tie_33_4_allocates_34_33_33() {
    assert_eq!(
        pricing::allocate_line_amounts(&[33_400, 33_400, 33_400]),
        (100, vec![34, 33, 33])
    );
}

// --- BR-ORD-013 (2 rows) ---

#[test]
fn br_ord_013_row_1_exact_1500_cents_allowed() {
    let (ord, _) = order::place(
        "O-1".to_owned(),
        "CUST-1".to_owned(),
        "ada@example.com".to_owned(),
        d("2026-03-04"),
        valid_addr(),
        None,
        &[line_in("ITEM-1500", RequestedQuantity::Pieces(1))],
        &base_catalogue(),
        ts("2026-03-02T10:15:00Z"),
    )
    .unwrap();
    assert_eq!(ord.estimated_merchandise_total_cents, 1500);
}

#[test]
fn br_ord_013_row_2_1499_cents_refused() {
    assert_eq!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            None,
            &[line_in("ITEM-1499", RequestedQuantity::Pieces(1))],
            &base_catalogue(),
            ts("2026-03-02T10:15:00Z"),
        ),
        Err(PlacementRefusal::BelowMinimumOrderValue {
            estimated_merchandise_total_cents: 1499,
            minimum_cents: 1500,
        })
    );
}

// --- BR-ORD-014 (3 rows) ---

#[test]
fn br_ord_014_row_1_1981_cents_fee_490() {
    assert_eq!(pricing::delivery_fee_cents(1981), 490);
}

#[test]
fn br_ord_014_row_2_3999_cents_fee_490() {
    assert_eq!(pricing::delivery_fee_cents(3999), 490);
}

#[test]
fn br_ord_014_row_3_4000_cents_fee_0() {
    assert_eq!(pricing::delivery_fee_cents(4000), 0);
}

// --- BR-ORD-015 (3 rows) ---

#[test]
fn br_ord_015_row_1_worked_example_max_2001_and_2491() {
    let ord = placed_worked_order();
    assert_eq!(ord.maximum_merchandise_total_cents, 2001);
    assert_eq!(ord.maximum_total_cents, 2491);
}

#[test]
fn br_ord_015_row_2_10kg_at_200_max_2200_and_2690() {
    let cat = HashMap::from([(
        "POT-10K".to_owned(),
        prod(
            "POT-10K",
            "Potatoes",
            SellingMethod::Weighed,
            200,
            OfferStatus::OnOffer,
        ),
    )]);
    let (ord, _) = order::place(
        "O-2".to_owned(),
        "CUST-1".to_owned(),
        "ada@example.com".to_owned(),
        d("2026-03-04"),
        valid_addr(),
        None,
        &[line_in("POT-10K", RequestedQuantity::Grams(10_000))],
        &cat,
        ts("2026-03-02T10:15:00Z"),
    )
    .unwrap();
    assert_eq!(ord.delivery_fee_cents, 490);
    assert_eq!(ord.maximum_merchandise_total_cents, 2200);
    assert_eq!(ord.maximum_total_cents, 2690);
}

#[test]
fn br_ord_015_row_3_50g_penny_plus_4000_piece_max_4000_and_free_delivery() {
    let cat = HashMap::from([
        (
            "HERB-1C".to_owned(),
            prod(
                "HERB-1C",
                "Herbs",
                SellingMethod::Weighed,
                1,
                OfferStatus::OnOffer,
            ),
        ),
        (
            "HAMP-40".to_owned(),
            prod(
                "HAMP-40",
                "Hamper",
                SellingMethod::Unit,
                4000,
                OfferStatus::OnOffer,
            ),
        ),
    ]);
    let (ord, _) = order::place(
        "O-3".to_owned(),
        "CUST-1".to_owned(),
        "ada@example.com".to_owned(),
        d("2026-03-04"),
        valid_addr(),
        None,
        &[
            line_in("HERB-1C", RequestedQuantity::Grams(50)),
            line_in("HAMP-40", RequestedQuantity::Pieces(1)),
        ],
        &cat,
        ts("2026-03-02T10:15:00Z"),
    )
    .unwrap();
    assert_eq!(ord.delivery_fee_cents, 0);
    assert_eq!(ord.maximum_merchandise_total_cents, 4000);
    assert_eq!(ord.maximum_total_cents, 4000);
}

// --- BR-ORD-016 (2 rows) ---

#[test]
fn br_ord_016_row_1_worked_example_final_1889_and_2379() {
    let ord = finalized_worked_order();
    assert!(matches!(
        ord.stage,
        OrderStage::Finalized {
            final_merchandise_total_cents: 1889,
            final_total_cents: 2379,
            ..
        }
    ));
}

#[test]
fn br_ord_016_row_2_1g_at_1c_and_0_pieces_free_delivery_final_0() {
    let cat = HashMap::from([
        (
            "HERB-1C".to_owned(),
            prod(
                "HERB-1C",
                "Herbs",
                SellingMethod::Weighed,
                1,
                OfferStatus::OnOffer,
            ),
        ),
        (
            "HAMP-40".to_owned(),
            prod(
                "HAMP-40",
                "Hamper",
                SellingMethod::Unit,
                4000,
                OfferStatus::OnOffer,
            ),
        ),
    ]);
    let (ord, _) = order::place(
        "O-3".to_owned(),
        "CUST-1".to_owned(),
        "ada@example.com".to_owned(),
        d("2026-03-04"),
        valid_addr(),
        None,
        &[
            line_in("HERB-1C", RequestedQuantity::Grams(50)),
            line_in("HAMP-40", RequestedQuantity::Pieces(1)),
        ],
        &cat,
        ts("2026-03-02T10:15:00Z"),
    )
    .unwrap();
    let (conf, _) = order::confirm(&ord, 4000, ts("2026-03-02T10:17:00Z"));
    let (fin, _) = order::finalize_total(
        &conf,
        &HashMap::from([
            ("HERB-1C".to_owned(), PickedQuantity::Grams(1)),
            ("HAMP-40".to_owned(), PickedQuantity::Pieces(0)),
        ]),
        ts("2026-03-04T07:40:00Z"),
    );
    assert!(matches!(
        fin.stage,
        OrderStage::Finalized {
            final_merchandise_total_cents: 0,
            final_total_cents: 0,
            ..
        }
    ));
}

// --- BR-ORD-017 (2 rows) ---

#[test]
fn br_ord_017_row_1_awaiting_payment_confirms_and_emits_order_confirmed() {
    let (ord, evts) = order::confirm(&placed_worked_order(), 2491, ts("2026-03-02T10:17:00Z"));
    assert!(matches!(ord.stage, OrderStage::Confirmed { .. }));
    assert!(matches!(
        evts.as_slice(),
        [OrderingEvent::OrderConfirmed { .. }]
    ));
}

#[test]
fn br_ord_017_row_2_cancelled_stays_cancelled_and_emits_nothing() {
    let (can, _, _) = order::cancel(
        Some(&placed_worked_order()),
        "CUST-1",
        ts("2026-03-02T10:16:00Z"),
    )
    .unwrap();
    let (after, evts) = order::confirm(&can, 2491, ts("2026-03-02T10:17:00Z"));
    assert!(matches!(
        after.stage,
        OrderStage::Cancelled {
            reason: CancellationReason::CustomerRequest,
            ..
        }
    ));
    assert!(evts.is_empty());
}

// --- BR-ORD-018 (3 rows) ---

#[test]
fn br_ord_018_row_1_confirmed_before_cutoff_cancelled() {
    let (ord, reason, evt) = order::cancel(
        Some(&confirmed_worked_order()),
        "CUST-1",
        ts("2026-03-03T19:59:00Z"),
    )
    .unwrap();
    assert_eq!(reason, CancellationReason::CustomerRequest);
    assert!(matches!(evt, Some(OrderingEvent::OrderCancelled { .. })));
    assert!(matches!(
        ord.stage,
        OrderStage::Cancelled {
            reason: CancellationReason::CustomerRequest,
            ..
        }
    ));
}

#[test]
fn br_ord_018_row_2_confirmed_at_exact_cutoff_refused() {
    assert_eq!(
        order::cancel(
            Some(&confirmed_worked_order()),
            "CUST-1",
            ts("2026-03-03T20:00:00Z"),
        ),
        Err(CancelRefusal::OrderCutOffReached(ts(
            "2026-03-03T20:00:00Z"
        )))
    );
}

#[test]
fn br_ord_018_row_3_awaiting_payment_before_cutoff_cancelled() {
    let (ord, reason, evt) = order::cancel(
        Some(&placed_worked_order()),
        "CUST-1",
        ts("2026-03-02T09:00:00Z"),
    )
    .unwrap();
    assert_eq!(reason, CancellationReason::CustomerRequest);
    assert!(matches!(evt, Some(OrderingEvent::OrderCancelled { .. })));
    assert!(matches!(
        ord.stage,
        OrderStage::Cancelled {
            reason: CancellationReason::CustomerRequest,
            ..
        }
    ));
}

// --- BR-ORD-019 (3 rows) ---

#[test]
fn br_ord_019_row_1_awaiting_payment_payment_lapsed_cancels() {
    let (ord, evts) = order::cancel_lapsed(&placed_worked_order(), ts("2026-03-03T20:00:00Z"));
    assert!(matches!(
        ord.stage,
        OrderStage::Cancelled {
            reason: CancellationReason::PaymentLapsed,
            ..
        }
    ));
    assert_eq!(
        evts,
        vec![OrderingEvent::OrderCancelled {
            order_number: "O-1001".to_owned(),
            reason: CancellationReason::PaymentLapsed,
            occurred_at: ts("2026-03-03T20:00:00Z"),
        }]
    );
}

#[test]
fn br_ord_019_row_2_confirmed_shipment_unfulfillable_cancels() {
    let (ord, evts) =
        order::cancel_unfulfillable(&confirmed_worked_order(), ts("2026-03-04T07:40:00Z"));
    assert!(matches!(
        ord.stage,
        OrderStage::Cancelled {
            reason: CancellationReason::ShipmentUnfulfillable,
            ..
        }
    ));
    assert_eq!(
        evts,
        vec![OrderingEvent::OrderCancelled {
            order_number: "O-1001".to_owned(),
            reason: CancellationReason::ShipmentUnfulfillable,
            occurred_at: ts("2026-03-04T07:40:00Z"),
        }]
    );
}

#[test]
fn br_ord_019_row_3_cancelled_customer_request_preserves_reason_on_lapse() {
    let (can, _, _) = order::cancel(
        Some(&placed_worked_order()),
        "CUST-1",
        ts("2026-03-03T19:59:59Z"),
    )
    .unwrap();
    let (after, evts) = order::cancel_lapsed(&can, ts("2026-03-03T20:00:00Z"));
    assert!(matches!(
        after.stage,
        OrderStage::Cancelled {
            reason: CancellationReason::CustomerRequest,
            ..
        }
    ));
    assert!(evts.is_empty());
}

// --- BR-ORD-020 (4 rows) ---

#[test]
fn br_ord_020_row_1_parcel_lost_2379_grants_delivery_refund() {
    let (_, evts) = order::record_delivery_failure(
        &dispatched_worked_order(),
        FailureReason::ParcelLost,
        || "REF-1".to_owned(),
        ts("2026-03-04T11:20:00Z"),
    );
    assert_eq!(evts.len(), 2);
    assert!(matches!(
        &evts[0],
        OrderingEvent::OrderUndelivered {
            order_number,
            failure_reason: FailureReason::ParcelLost,
            delivery_refund: Some((ref_id, 2379)),
            ..
        } if order_number == "O-1001" && ref_id == "REF-1"
    ));
    assert!(matches!(
        &evts[1],
        OrderingEvent::RefundGranted { order_number, .. } if order_number == "O-1001"
    ));
}

#[test]
fn br_ord_020_row_2_parcel_damaged_2379_grants_delivery_refund() {
    let (_, evts) = order::record_delivery_failure(
        &dispatched_worked_order(),
        FailureReason::ParcelDamaged,
        || "REF-1".to_owned(),
        ts("2026-03-04T11:20:00Z"),
    );
    assert_eq!(evts.len(), 2);
    assert!(matches!(
        &evts[0],
        OrderingEvent::OrderUndelivered {
            order_number,
            failure_reason: FailureReason::ParcelDamaged,
            delivery_refund: Some((ref_id, 2379)),
            ..
        } if order_number == "O-1001" && ref_id == "REF-1"
    ));
    assert!(matches!(
        &evts[1],
        OrderingEvent::RefundGranted { order_number, .. } if order_number == "O-1001"
    ));
}

#[test]
fn br_ord_020_row_3_parcel_lost_zero_final_total_no_refund() {
    let cat = HashMap::from([
        (
            "HERB-1C".to_owned(),
            prod(
                "HERB-1C",
                "Herbs",
                SellingMethod::Weighed,
                1,
                OfferStatus::OnOffer,
            ),
        ),
        (
            "HAMP-40".to_owned(),
            prod(
                "HAMP-40",
                "Hamper",
                SellingMethod::Unit,
                4000,
                OfferStatus::OnOffer,
            ),
        ),
    ]);
    let (ord, _) = order::place(
        "O-Z".to_owned(),
        "CUST-1".to_owned(),
        "ada@example.com".to_owned(),
        d("2026-03-04"),
        valid_addr(),
        None,
        &[
            line_in("HERB-1C", RequestedQuantity::Grams(50)),
            line_in("HAMP-40", RequestedQuantity::Pieces(1)),
        ],
        &cat,
        ts("2026-03-02T10:15:00Z"),
    )
    .unwrap();
    let (conf, _) = order::confirm(&ord, 4000, ts("2026-03-02T10:17:00Z"));
    let (fin, _) = order::finalize_total(
        &conf,
        &HashMap::from([
            ("HERB-1C".to_owned(), PickedQuantity::Grams(1)),
            ("HAMP-40".to_owned(), PickedQuantity::Pieces(0)),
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
    let (_, evts) = order::record_delivery_failure(
        &disp,
        FailureReason::ParcelLost,
        || "REF-Z".to_owned(),
        ts("2026-03-04T11:20:00Z"),
    );
    assert_eq!(evts.len(), 1);
    assert!(matches!(
        &evts[0],
        OrderingEvent::OrderUndelivered {
            order_number,
            failure_reason: FailureReason::ParcelLost,
            delivery_refund: None,
            ..
        } if order_number == "O-Z"
    ));
}

#[test]
fn br_ord_020_row_4_recipient_absent_2379_no_refund() {
    let (_, evts) = order::record_delivery_failure(
        &dispatched_worked_order(),
        FailureReason::RecipientAbsent,
        || "REF-1".to_owned(),
        ts("2026-03-04T11:20:00Z"),
    );
    assert_eq!(evts.len(), 1);
    assert!(matches!(
        &evts[0],
        OrderingEvent::OrderUndelivered {
            order_number,
            failure_reason: FailureReason::RecipientAbsent,
            delivery_refund: None,
            ..
        } if order_number == "O-1001"
    ));
}

// --- BR-ORD-021 (6 rows) ---

#[test]
fn br_ord_021_row_1_dispatched_order_refused() {
    assert_eq!(
        order::request_line_refund(
            Some(&dispatched_worked_order()),
            "CUST-1",
            "PEAR-CONF",
            "poor-quality",
            "REF-1".to_owned(),
            ts("2026-03-04T11:25:00Z"),
        ),
        Err(LineRefundRefusal::OrderNotDelivered("dispatched"))
    );
}

#[test]
fn br_ord_021_row_2_line_1_delivered_within_window_granted_109() {
    let (_, refund, _) = order::request_line_refund(
        Some(&delivered_four_line_order()),
        "CUST-1",
        "PEAR-CONF",
        "poor-quality",
        "REF-1".to_owned(),
        ts("2026-03-05T09:00:00Z"),
    )
    .unwrap();
    assert_eq!(refund.amount_cents, 109);
}

#[test]
fn br_ord_021_row_3_same_line_fresh_key_already_refunded_refused() {
    let (after1, _, _) = order::request_line_refund(
        Some(&delivered_four_line_order()),
        "CUST-1",
        "PEAR-CONF",
        "poor-quality",
        "REF-1".to_owned(),
        ts("2026-03-05T09:00:00Z"),
    )
    .unwrap();
    assert_eq!(
        order::request_line_refund(
            Some(&after1),
            "CUST-1",
            "PEAR-CONF",
            "poor-quality",
            "REF-2".to_owned(),
            ts("2026-03-05T10:00:00Z"),
        ),
        Err(LineRefundRefusal::LineAlreadyRefunded)
    );
}

#[test]
fn br_ord_021_row_4_zero_charged_line_2_refused() {
    assert_eq!(
        order::request_line_refund(
            Some(&delivered_four_line_order()),
            "CUST-1",
            "APPL-GALA",
            "poor-quality",
            "REF-1".to_owned(),
            ts("2026-03-05T09:00:00Z"),
        ),
        Err(LineRefundRefusal::NothingCharged)
    );
}

#[test]
fn br_ord_021_row_5_exact_48h_boundary_friday_1120_granted_1780() {
    let (_, refund, _) = order::request_line_refund(
        Some(&delivered_four_line_order()),
        "CUST-1",
        "OIL-OLIV-1L",
        "damaged",
        "REF-3".to_owned(),
        ts("2026-03-06T11:20:00Z"),
    )
    .unwrap();
    assert_eq!(refund.amount_cents, 1780);
}

#[test]
fn br_ord_021_row_6_past_48h_boundary_friday_1121_refused() {
    let del_order = delivered_four_line_order();
    assert!(matches!(del_order.stage, OrderStage::Delivered { .. }));
    assert_eq!(
        order::request_line_refund(
            Some(&del_order),
            "CUST-1",
            "TRUF-GOLD",
            "poor-quality",
            "REF-4".to_owned(),
            ts("2026-03-06T11:21:00Z"),
        ),
        Err(LineRefundRefusal::OutsideRefundWindow {
            from: ts("2026-03-04T11:20:00Z"),
            to: ts("2026-03-06T11:20:00Z"),
        })
    );
}

// --- BR-ORD-022 (5 rows) ---

#[test]
fn br_ord_022_row_1_complete_delivery_address_allowed() {
    assert!(types::blank_address_fields(&valid_addr()).is_empty());
}

#[test]
fn br_ord_022_row_2_blank_or_whitespace_address_fields_refused() {
    let bad_addr = DeliveryAddress {
        recipient_name: String::new(),
        street_and_number: "   ".to_owned(),
        city: "London".to_owned(),
        postcode: "SW1A 1AA".to_owned(),
    };
    assert_eq!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            bad_addr,
            None,
            &[line_in("ITEM-1500", RequestedQuantity::Pieces(1))],
            &base_catalogue(),
            ts("2026-03-02T10:15:00Z"),
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::AddressFieldBlank("recipient_name"),
            PlacementViolation::AddressFieldBlank("street_and_number"),
        ]))
    );
}

#[test]
fn br_ord_022_row_3_white_space_only_address_fields_refused() {
    assert_eq!(
        types::blank_address_fields(&address_filled_with("\u{00A0}\u{3000}")),
        ["recipient_name", "street_and_number", "city", "postcode"]
    );
}

#[test]
fn br_ord_022_row_4_control_only_address_fields_refused() {
    assert_eq!(
        types::blank_address_fields(&address_filled_with("\u{0007}")),
        ["recipient_name", "street_and_number", "city", "postcode"]
    );
}

#[test]
fn br_ord_022_row_5_white_space_beside_visible_characters_allowed() {
    assert!(types::blank_address_fields(&address_filled_with("\u{00A0}London")).is_empty());
}

fn address_filled_with(value: &str) -> DeliveryAddress {
    DeliveryAddress {
        recipient_name: value.to_owned(),
        street_and_number: value.to_owned(),
        city: value.to_owned(),
        postcode: value.to_owned(),
    }
}

// --- BR-ORD-023 (5 rows) ---

#[test]
fn br_ord_023_row_1_valid_code_and_name_allowed() {
    assert!(catalogue::add_product(None, "PEAR-CONF", "Conference pears", "weighed", 201).is_ok());
}

#[test]
fn br_ord_023_row_2_blank_product_code_refused() {
    assert_eq!(
        catalogue::add_product(None, "", "Conference pears", "weighed", 201),
        Err(CatalogueRefusal::ProductCodeBlank)
    );
    assert_eq!(
        catalogue::add_product(None, "   ", "Conference pears", "weighed", 201),
        Err(CatalogueRefusal::ProductCodeBlank)
    );
}

#[test]
fn br_ord_023_row_3_blank_product_name_refused() {
    assert_eq!(
        catalogue::add_product(None, "PLUM-RED", "   ", "weighed", 201),
        Err(CatalogueRefusal::ProductNameBlank)
    );
}

#[test]
fn br_ord_023_row_4_invisible_product_code_refused() {
    for invisible in ["\u{00A0}", "\u{0007}"] {
        assert_eq!(
            catalogue::add_product(None, invisible, "Conference pears", "weighed", 201),
            Err(CatalogueRefusal::ProductCodeBlank)
        );
    }
}

#[test]
fn br_ord_023_row_5_invisible_product_name_refused() {
    for invisible in ["\u{00A0}", "\u{0007}"] {
        assert_eq!(
            catalogue::add_product(None, "PLUM-RED", invisible, "weighed", 201),
            Err(CatalogueRefusal::ProductNameBlank)
        );
    }
}

// --- BR-ORD-024 (4 rows) ---

#[test]
fn br_ord_024_row_1_add_weighed_product_allowed() {
    let p = catalogue::add_product(None, "PEAR-CONF", "Pears", "weighed", 201).unwrap();
    assert_eq!(p.selling_method, SellingMethod::Weighed);
}

#[test]
fn br_ord_024_row_2_unknown_selling_method_refused() {
    assert_eq!(
        catalogue::add_product(None, "PEAR-CONF", "Pears", "by box", 201),
        Err(CatalogueRefusal::SellingMethodUnknown)
    );
}

#[test]
fn br_ord_024_row_3_withdraw_and_add_new_code_with_unit_allowed() {
    let p1 = catalogue::add_product(None, "PEAR-CONF", "Pears", "weighed", 201).unwrap();
    let w1 = catalogue::change_offer_status(Some(&p1), "withdrawn").unwrap();
    assert_eq!(w1.offer_status, OfferStatus::Withdrawn);
    let p2 = catalogue::add_product(None, "PEAR-BAG", "Bag of pears", "unit", 350).unwrap();
    assert_eq!(p2.selling_method, SellingMethod::Unit);
}

#[test]
fn br_ord_024_row_4_selling_method_immutable_on_registered_product() {
    let p1 = catalogue::add_product(None, "PEAR-CONF", "Pears", "weighed", 201).unwrap();
    assert_eq!(
        catalogue::add_product(Some(&p1), "PEAR-CONF", "Pears", "unit", 201),
        Err(CatalogueRefusal::ProductCodeTaken)
    );
    let p2 = catalogue::set_price(Some(&p1), 250).unwrap();
    let p3 = catalogue::change_offer_status(Some(&p2), "withdrawn").unwrap();
    assert_eq!(p3.selling_method, SellingMethod::Weighed);
}

// --- BR-ORD-025 (4 rows) ---

#[test]
fn br_ord_025_row_1_available_code_add_allowed() {
    assert!(catalogue::add_product(None, "PEAR-CONF", "Pears", "weighed", 201).is_ok());
}

#[test]
fn br_ord_025_row_2_registered_code_add_refused() {
    let p = prod(
        "PEAR-CONF",
        "Pears",
        SellingMethod::Weighed,
        201,
        OfferStatus::OnOffer,
    );
    assert_eq!(
        catalogue::add_product(Some(&p), "PEAR-CONF", "Pears", "weighed", 201),
        Err(CatalogueRefusal::ProductCodeTaken)
    );
}

#[test]
fn br_ord_025_row_3_registered_code_set_price_and_status_allowed() {
    let p = prod(
        "PEAR-CONF",
        "Pears",
        SellingMethod::Weighed,
        201,
        OfferStatus::OnOffer,
    );
    let p2 = catalogue::set_price(Some(&p), 249).unwrap();
    let p3 = catalogue::change_offer_status(Some(&p2), "withdrawn").unwrap();
    assert_eq!(p3.price_cents, 249);
    assert_eq!(p3.offer_status, OfferStatus::Withdrawn);
}

#[test]
fn br_ord_025_row_4_unregistered_code_set_price_and_status_refused() {
    assert_eq!(
        catalogue::set_price(None, 249),
        Err(CatalogueRefusal::ProductNotFound)
    );
    assert_eq!(
        catalogue::change_offer_status(None, "withdrawn"),
        Err(CatalogueRefusal::ProductNotFound)
    );
}

// --- BR-ORD-026 (4 rows) ---

#[test]
fn br_ord_026_row_1_weighed_product_grams_allowed() {
    assert!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            None,
            &[
                line_in("PEAR-CONF", RequestedQuantity::Grams(500)),
                line_in("ITEM-1500", RequestedQuantity::Pieces(1)),
            ],
            &base_catalogue(),
            ts("2026-03-02T10:15:00Z"),
        )
        .is_ok()
    );
}

#[test]
fn br_ord_026_row_2_weighed_product_pieces_refused() {
    assert_eq!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            None,
            &[line_in("PEAR-CONF", RequestedQuantity::Pieces(3))],
            &base_catalogue(),
            ts("2026-03-02T10:15:00Z"),
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::MeasureMismatch {
                product_code: "PEAR-CONF".to_owned(),
                selling_method: SellingMethod::Weighed,
            }
        ]))
    );
}

#[test]
fn br_ord_026_row_3_unit_product_pieces_allowed() {
    assert!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            None,
            &[line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(2))],
            &base_catalogue(),
            ts("2026-03-02T10:15:00Z"),
        )
        .is_ok()
    );
}

#[test]
fn br_ord_026_row_4_unit_product_grams_refused() {
    assert_eq!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            None,
            &[line_in("OIL-OLIV-1L", RequestedQuantity::Grams(500))],
            &base_catalogue(),
            ts("2026-03-02T10:15:00Z"),
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::MeasureMismatch {
                product_code: "OIL-OLIV-1L".to_owned(),
                selling_method: SellingMethod::Unit,
            }
        ]))
    );
}

// --- BR-ORD-027 (12 rows) ---

#[test]
fn br_ord_027_row_1_omitted_delivery_note_allowed() {
    let (ord, _) = order::place(
        "O-1".to_owned(),
        "CUST-1".to_owned(),
        "ada@example.com".to_owned(),
        d("2026-03-04"),
        valid_addr(),
        None,
        &[line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(2))],
        &base_catalogue(),
        ts("2026-03-02T10:15:00Z"),
    )
    .unwrap();
    assert_eq!(ord.delivery_note, None);
}

#[test]
fn br_ord_027_row_2_normal_delivery_note_allowed() {
    let note = "Leave by the back gate";
    assert!(order::is_valid_delivery_note(note));
    let (ord, _) = order::place(
        "O-1".to_owned(),
        "CUST-1".to_owned(),
        "ada@example.com".to_owned(),
        d("2026-03-04"),
        valid_addr(),
        Some(note.to_owned()),
        &[line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(2))],
        &base_catalogue(),
        ts("2026-03-02T10:15:00Z"),
    )
    .unwrap();
    assert_eq!(ord.delivery_note.as_deref(), Some(note));
}

#[test]
fn br_ord_027_row_3_single_code_point_allowed() {
    assert!(order::is_valid_delivery_note("A"));
    let (ord, _) = order::place(
        "O-1".to_owned(),
        "CUST-1".to_owned(),
        "ada@example.com".to_owned(),
        d("2026-03-04"),
        valid_addr(),
        Some("A".to_owned()),
        &[line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(2))],
        &base_catalogue(),
        ts("2026-03-02T10:15:00Z"),
    )
    .unwrap();
    assert_eq!(ord.delivery_note.as_deref(), Some("A"));
}

#[test]
fn br_ord_027_row_4_200_code_points_199_graphemes_allowed() {
    let note = format!("{}e\u{0301}", "a".repeat(198));
    assert_eq!(note.chars().count(), 200);
    assert!(order::is_valid_delivery_note(&note));
    let (ord, _) = order::place(
        "O-1".to_owned(),
        "CUST-1".to_owned(),
        "ada@example.com".to_owned(),
        d("2026-03-04"),
        valid_addr(),
        Some(note.clone()),
        &[line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(2))],
        &base_catalogue(),
        ts("2026-03-02T10:15:00Z"),
    )
    .unwrap();
    assert_eq!(ord.delivery_note, Some(note));
}

#[test]
fn br_ord_027_row_5_201_code_points_200_graphemes_refused() {
    let note = format!("{}e\u{0301}", "a".repeat(199));
    assert_eq!(note.chars().count(), 201);
    assert!(!order::is_valid_delivery_note(&note));
    assert_eq!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            Some(note),
            &[line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(2))],
            &base_catalogue(),
            ts("2026-03-02T10:15:00Z"),
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::DeliveryNoteInvalid
        ]))
    );
}

#[test]
fn br_ord_027_row_6_empty_delivery_note_refused() {
    assert!(!order::is_valid_delivery_note(""));
    assert_eq!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            Some(String::new()),
            &[line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(2))],
            &base_catalogue(),
            ts("2026-03-02T10:15:00Z"),
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::DeliveryNoteInvalid
        ]))
    );
}

#[test]
fn br_ord_027_row_7_leading_ascii_space_refused() {
    assert!(!order::is_valid_delivery_note(" Leave by the back gate"));
    assert_eq!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            Some(" Leave by the back gate".to_owned()),
            &[line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(2))],
            &base_catalogue(),
            ts("2026-03-02T10:15:00Z"),
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::DeliveryNoteInvalid
        ]))
    );
}

#[test]
fn br_ord_027_row_8_trailing_ascii_space_refused() {
    assert!(!order::is_valid_delivery_note("Leave by the back gate "));
    assert_eq!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            Some("Leave by the back gate ".to_owned()),
            &[line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(2))],
            &base_catalogue(),
            ts("2026-03-02T10:15:00Z"),
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::DeliveryNoteInvalid
        ]))
    );
}

#[test]
fn br_ord_027_row_9_leading_and_trailing_nbsp_allowed() {
    let note = "\u{00A0}Ring bell\u{00A0}";
    assert!(order::is_valid_delivery_note(note));
    let (ord, _) = order::place(
        "O-1".to_owned(),
        "CUST-1".to_owned(),
        "ada@example.com".to_owned(),
        d("2026-03-04"),
        valid_addr(),
        Some(note.to_owned()),
        &[line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(2))],
        &base_catalogue(),
        ts("2026-03-02T10:15:00Z"),
    )
    .unwrap();
    assert_eq!(ord.delivery_note.as_deref(), Some(note));
}

#[test]
fn br_ord_027_row_10_c0_control_newline_refused() {
    assert!(!order::is_valid_delivery_note("Line 1\nLine 2"));
    assert_eq!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            Some("Line 1\nLine 2".to_owned()),
            &[line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(2))],
            &base_catalogue(),
            ts("2026-03-02T10:15:00Z"),
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::DeliveryNoteInvalid
        ]))
    );
}

#[test]
fn br_ord_027_row_11_del_control_refused() {
    assert!(!order::is_valid_delivery_note("Ring\u{007F}bell"));
    assert_eq!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            Some("Ring\u{007F}bell".to_owned()),
            &[line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(2))],
            &base_catalogue(),
            ts("2026-03-02T10:15:00Z"),
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::DeliveryNoteInvalid
        ]))
    );
}

#[test]
fn br_ord_027_row_12_c1_control_nel_refused() {
    assert!(!order::is_valid_delivery_note("Ring\u{0085}bell"));
    assert_eq!(
        order::place(
            "O-1".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            valid_addr(),
            Some("Ring\u{0085}bell".to_owned()),
            &[line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(2))],
            &base_catalogue(),
            ts("2026-03-02T10:15:00Z"),
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::DeliveryNoteInvalid
        ]))
    );
}

// --- order_test parity (3 tests) ---

fn sample_catalogue() -> HashMap<String, Product> {
    let mut cat = base_catalogue();
    cat.insert(
        "OLD-PROD".to_owned(),
        prod(
            "OLD-PROD",
            "Old item",
            SellingMethod::Unit,
            500,
            OfferStatus::Withdrawn,
        ),
    );
    cat
}

#[test]
fn catalogue_rules() {
    assert_eq!(
        catalogue::add_product(None, "   ", "Pears", "weighed", 200),
        Err(CatalogueRefusal::ProductCodeBlank)
    );
    assert_eq!(
        catalogue::add_product(None, "P-1", "   ", "weighed", 200),
        Err(CatalogueRefusal::ProductNameBlank)
    );
    assert_eq!(
        catalogue::add_product(None, "P-1", "Pears", "litres", 200),
        Err(CatalogueRefusal::SellingMethodUnknown)
    );
    assert_eq!(
        catalogue::add_product(None, "P-1", "Pears", "weighed", 0),
        Err(CatalogueRefusal::ProductPriceBelowOneCent)
    );

    let p = catalogue::add_product(None, "P-1", "Pears", "weighed", 201).unwrap();
    assert_eq!(
        catalogue::add_product(Some(&p), "P-1", "Other", "unit", 500),
        Err(CatalogueRefusal::ProductCodeTaken)
    );
    assert_eq!(
        catalogue::set_price(None, 300),
        Err(CatalogueRefusal::ProductNotFound)
    );
    assert_eq!(
        catalogue::set_price(Some(&p), 0),
        Err(CatalogueRefusal::ProductPriceBelowOneCent)
    );
    let repriced = catalogue::set_price(Some(&p), 249).unwrap();
    assert_eq!(repriced.price_cents, 249);
    assert_eq!(repriced.selling_method, SellingMethod::Weighed);

    assert_eq!(
        catalogue::change_offer_status(Some(&repriced), "paused"),
        Err(CatalogueRefusal::OfferStatusUnknown)
    );
    let withdrawn = catalogue::change_offer_status(Some(&repriced), "withdrawn").unwrap();
    assert_eq!(withdrawn.offer_status, OfferStatus::Withdrawn);
}

#[test]
fn order_placement_accumulates_all_violations_and_checks_minimum() {
    let delivery = d("2026-03-04");
    let after_cutoff = ts("2026-03-03T20:00:00Z");
    let bad_addr = DeliveryAddress {
        recipient_name: String::new(),
        street_and_number: "12 High St".to_owned(),
        city: "   ".to_owned(),
        postcode: "SW1A 1AA".to_owned(),
    };
    assert_eq!(
        order::place(
            "O-1001".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            delivery,
            bad_addr,
            None,
            &[],
            &sample_catalogue(),
            after_cutoff,
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::OrderCutOffReached(after_cutoff),
            PlacementViolation::AddressFieldBlank("recipient_name"),
            PlacementViolation::AddressFieldBlank("city"),
            PlacementViolation::NoOrderLine,
        ]))
    );

    let before_cutoff = ts("2026-03-02T10:15:00Z");
    assert_eq!(
        order::place(
            "O-1001".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            delivery,
            valid_addr(),
            None,
            &[
                line_in("PEAR-CONF", RequestedQuantity::Grams(520)),
                line_in("PEAR-CONF", RequestedQuantity::Grams(500)),
                line_in("OLD-PROD", RequestedQuantity::Pieces(1)),
                line_in("OIL-OLIV-1L", RequestedQuantity::Grams(500)),
                line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(51)),
            ],
            &sample_catalogue(),
            before_cutoff,
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::WeightOutOfBounds("PEAR-CONF".to_owned()),
            PlacementViolation::ProductRepeated("PEAR-CONF".to_owned()),
            PlacementViolation::ProductNotOnOffer("OLD-PROD".to_owned()),
            PlacementViolation::MeasureMismatch {
                product_code: "OIL-OLIV-1L".to_owned(),
                selling_method: SellingMethod::Unit,
            },
            PlacementViolation::ProductRepeated("OIL-OLIV-1L".to_owned()),
        ]))
    );

    assert_eq!(
        order::place(
            "O-1001".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            delivery,
            valid_addr(),
            None,
            &[line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(51))],
            &sample_catalogue(),
            before_cutoff,
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::PieceCountOutOfBounds("OIL-OLIV-1L".to_owned())
        ]))
    );

    assert_eq!(
        order::place(
            "O-1001".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            delivery,
            DeliveryAddress {
                recipient_name: "Ada Lovelace".to_owned(),
                street_and_number: "12 High St".to_owned(),
                city: "London".to_owned(),
                postcode: String::new(),
            },
            None,
            &[line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(2))],
            &sample_catalogue(),
            before_cutoff,
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::AddressFieldBlank("postcode")
        ]))
    );
    assert_eq!(
        order::place(
            "O-1001".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            delivery,
            DeliveryAddress {
                recipient_name: "Ada Lovelace".to_owned(),
                street_and_number: "12 High St".to_owned(),
                city: "London".to_owned(),
                postcode: "   ".to_owned(),
            },
            None,
            &[line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(2))],
            &sample_catalogue(),
            before_cutoff,
        ),
        Err(PlacementRefusal::OrderRequestInvalid(vec![
            PlacementViolation::AddressFieldBlank("postcode")
        ]))
    );

    assert_eq!(
        order::place(
            "O-1001".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            delivery,
            valid_addr(),
            None,
            &[line_in("PEAR-CONF", RequestedQuantity::Grams(500))],
            &sample_catalogue(),
            before_cutoff,
        ),
        Err(PlacementRefusal::BelowMinimumOrderValue {
            estimated_merchandise_total_cents: 101,
            minimum_cents: 1500,
        })
    );
}

#[test]
fn order_lifecycle_cancellation_and_refund_rules() {
    let delivery = d("2026-03-04");
    let t_place = ts("2026-03-02T10:15:00Z");
    let t_confirm = ts("2026-03-02T10:17:01Z");
    let t_cutoff = ts("2026-03-03T20:00:00Z");
    let t_pick = ts("2026-03-04T07:40:00Z");
    let t_dispatch = ts("2026-03-04T08:30:00Z");
    let t_deliver = ts("2026-03-04T11:20:00Z");
    let t_refund = ts("2026-03-05T09:00:00Z");
    let t_late_refund = ts("2026-03-06T11:20:01Z");

    let (placed, _) = order::place(
        "O-1001".to_owned(),
        "CUST-1".to_owned(),
        "ada@example.com".to_owned(),
        delivery,
        valid_addr(),
        None,
        &[
            line_in("PEAR-CONF", RequestedQuantity::Grams(500)),
            line_in("APPL-GALA", RequestedQuantity::Grams(500)),
            line_in("OIL-OLIV-1L", RequestedQuantity::Pieces(2)),
        ],
        &sample_catalogue(),
        t_place,
    )
    .unwrap();
    assert_eq!(placed.estimated_total_cents, 2471);
    assert_eq!(placed.maximum_total_cents, 2491);

    assert_eq!(
        order::cancel(Some(&placed), "OTHER", t_place),
        Err(CancelRefusal::OrderNotFound)
    );
    assert_eq!(
        order::cancel(Some(&placed), "CUST-1", t_cutoff),
        Err(CancelRefusal::OrderCutOffReached(t_cutoff))
    );
    assert_eq!(
        order::cancel(Some(&placed), "CUST-1", t_cutoff + Duration::seconds(60)),
        Err(CancelRefusal::OrderCutOffReached(t_cutoff))
    );

    let (confirmed, _) = order::confirm(&placed, 2491, t_confirm);
    assert_eq!(
        order::cancel(Some(&confirmed), "CUST-1", t_cutoff),
        Err(CancelRefusal::OrderCutOffReached(t_cutoff))
    );

    let picked = HashMap::from([
        ("PEAR-CONF".to_owned(), PickedQuantity::Grams(540)),
        ("APPL-GALA".to_owned(), PickedQuantity::Grams(0)),
        ("OIL-OLIV-1L".to_owned(), PickedQuantity::Pieces(2)),
    ]);
    let (finalized, _) = order::finalize_total(&confirmed, &picked, t_pick);
    assert_eq!(
        order::cancel(Some(&finalized), "CUST-1", t_pick),
        Err(CancelRefusal::OrderStageTooLate("finalized"))
    );
    assert_eq!(
        order::request_line_refund(
            Some(&finalized),
            "CUST-1",
            "PEAR-CONF",
            "poor-quality",
            "REF-1".to_owned(),
            t_pick,
        ),
        Err(LineRefundRefusal::OrderNotDelivered("finalized"))
    );

    let dispatched = order::record_dispatch(
        &finalized,
        "C-1".to_owned(),
        "TRACK-22".to_owned(),
        t_dispatch,
        t_dispatch,
    );
    let (_, lost_events) = order::record_delivery_failure(
        &dispatched,
        FailureReason::ParcelLost,
        || "REF-9".to_owned(),
        t_deliver,
    );
    assert_eq!(lost_events.len(), 2);
    let (_, absent_events) = order::record_delivery_failure(
        &dispatched,
        FailureReason::RecipientAbsent,
        || "REF-10".to_owned(),
        t_deliver,
    );
    assert_eq!(absent_events.len(), 1);

    let delivered = order::record_delivery(&dispatched, t_deliver, t_deliver);
    assert_eq!(
        order::request_line_refund(
            Some(&delivered),
            "CUST-1",
            "PEAR-CONF",
            "bogus-reason",
            "REF-1".to_owned(),
            t_refund,
        ),
        Err(LineRefundRefusal::RefundReasonUnknown)
    );
    assert_eq!(
        order::request_line_refund(
            Some(&delivered),
            "CUST-1",
            "PEAR-CONF",
            "poor-quality",
            "REF-1".to_owned(),
            t_late_refund,
        ),
        Err(LineRefundRefusal::OutsideRefundWindow {
            from: t_deliver,
            to: t_deliver + Duration::hours(48),
        })
    );
    assert_eq!(
        order::request_line_refund(
            Some(&delivered),
            "CUST-1",
            "UNKNOWN",
            "poor-quality",
            "REF-1".to_owned(),
            t_refund,
        ),
        Err(LineRefundRefusal::ProductNotOnOrder)
    );
    assert_eq!(
        order::request_line_refund(
            Some(&delivered),
            "CUST-1",
            "APPL-GALA",
            "poor-quality",
            "REF-1".to_owned(),
            t_refund,
        ),
        Err(LineRefundRefusal::NothingCharged)
    );

    let (refunded_order, refund, _) = order::request_line_refund(
        Some(&delivered),
        "CUST-1",
        "PEAR-CONF",
        "poor-quality",
        "REF-1".to_owned(),
        t_refund,
    )
    .unwrap();
    assert_eq!(refund.amount_cents, 109);
    assert_eq!(
        order::request_line_refund(
            Some(&refunded_order),
            "CUST-1",
            "PEAR-CONF",
            "damaged",
            "REF-2".to_owned(),
            t_refund,
        ),
        Err(LineRefundRefusal::LineAlreadyRefunded)
    );
}

// --- pricing_test parity (2 tests) ---

#[test]
fn worked_example_pricing_and_largest_remainder() {
    let est_mc = [
        pricing::exact_requested_millicents(201, RequestedQuantity::Grams(500)),
        pricing::exact_requested_millicents(201, RequestedQuantity::Grams(500)),
        pricing::exact_requested_millicents(890, RequestedQuantity::Pieces(2)),
    ];
    assert_eq!(est_mc, [100_500, 100_500, 1_780_000]);
    assert_eq!(
        pricing::allocate_line_amounts(&est_mc),
        (1981, vec![101, 100, 1780])
    );
    assert_eq!(pricing::delivery_fee_cents(1981), 490);
    assert_eq!(pricing::delivery_fee_cents(3999), 490);
    assert_eq!(pricing::delivery_fee_cents(4000), 0);

    let max_mc = pricing::exact_maximum_millicents(201, RequestedQuantity::Grams(500))
        + pricing::exact_maximum_millicents(201, RequestedQuantity::Grams(500))
        + pricing::exact_maximum_millicents(890, RequestedQuantity::Pieces(2));
    assert_eq!(max_mc, 2_001_100);
    assert_eq!(pricing::round_half_up_cents(max_mc), 2001);

    let final_mc = [
        pricing::exact_picked_millicents(201, PickedQuantity::Grams(540)),
        pricing::exact_picked_millicents(201, PickedQuantity::Grams(0)),
        pricing::exact_picked_millicents(890, PickedQuantity::Pieces(2)),
    ];
    assert_eq!(
        pricing::allocate_line_amounts(&final_mc),
        (1889, vec![109, 0, 1780])
    );
}

#[test]
fn cut_off_respects_europe_london_dst() {
    assert_eq!(
        clock::format_rfc3339_utc(pricing::order_cut_off(d("2026-03-04"))),
        "2026-03-03T20:00:00Z"
    );
    assert_eq!(
        clock::format_rfc3339_utc(pricing::order_cut_off(d("2026-07-16"))),
        "2026-07-15T19:00:00Z"
    );
}

// --- Additional regression guard: second-truncated clock preserves same-second history ordering ---

#[test]
fn same_second_truncated_clock_preserves_causal_history_order() {
    let clk = SystemClock;
    let now = clk.now();
    assert_eq!(now.nanosecond(), 0);

    // Choose a delivery date far enough in the future so cut-off is not reached
    let delivery = now.date_naive() + Duration::days(3);
    let (placed, _) = order::place(
        "O-HIST".to_owned(),
        "CUST-1".to_owned(),
        "ada@example.com".to_owned(),
        delivery,
        valid_addr(),
        None,
        &[line_in("ITEM-1500", RequestedQuantity::Pieces(1))],
        &base_catalogue(),
        now,
    )
    .unwrap();

    // Wire-serialized Payment Authorized timestamp in the same second round-trips with nanosecond == 0
    // so Rust stable sort keeps causal order: Order Placed -> Payment Authorized -> Order Confirmed.
    let wire_ts = clock::parse_rfc3339_utc(&clock::format_rfc3339_utc(now)).unwrap();
    let (confirmed, _) = order::confirm(&placed, placed.maximum_total_cents, wire_ts);
    let names: Vec<&str> = confirmed.history.iter().map(|h| h.event.as_str()).collect();
    assert_eq!(
        names,
        vec!["Order Placed", "Payment Authorized", "Order Confirmed"]
    );
    assert_eq!(confirmed.latest_event_at(), Some(wire_ts));
}

#[test]
fn record_refund_paid_marks_only_matching_reference_when_multiple_refunds_exist() {
    let delivered = delivered_four_line_order();
    let t_ref1 = ts("2026-03-05T09:00:00Z");
    let t_ref2 = ts("2026-03-05T09:05:00Z");
    let t_paid1 = ts("2026-03-05T09:06:00Z");

    let (after_ref1, _, _) = order::request_line_refund(
        Some(&delivered),
        "CUST-1",
        "PEAR-CONF",
        "poor-quality",
        "REF-1".to_owned(),
        t_ref1,
    )
    .unwrap();
    let (after_ref2, _, _) = order::request_line_refund(
        Some(&after_ref1),
        "CUST-1",
        "OIL-OLIV-1L",
        "damaged",
        "REF-2".to_owned(),
        t_ref2,
    )
    .unwrap();
    assert_eq!(after_ref2.refunds.len(), 2);

    // Mark only REF-1 as paid -> REF-1 becomes Paid(t_paid1), REF-2 remains Granted
    let after_paid = order::record_refund_paid(&after_ref2, "REF-1", t_paid1);
    assert_eq!(after_paid.refunds.len(), 2);
    assert_eq!(after_paid.refunds[0].reference, "REF-1");
    assert_eq!(after_paid.refunds[0].stage, RefundStage::Paid(t_paid1));
    assert_eq!(after_paid.refunds[1].reference, "REF-2");
    assert_eq!(after_paid.refunds[1].stage, RefundStage::Granted);
    assert_eq!(after_paid.refunded_cents(), 109);
}

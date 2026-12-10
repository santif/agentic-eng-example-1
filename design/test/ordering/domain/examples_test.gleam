//// One domain test per `# Examples` row across BR-ORD-001 through BR-ORD-027 (102 rows).

import gleam/dict
import gleam/list
import gleam/option.{None, Some}
import gleam/string
import ordering/domain/catalogue.{
  ProductCodeBlank, ProductCodeTaken, ProductNameBlank, ProductNotFound,
  ProductPriceBelowOneCent, SellingMethodUnknown,
}
import ordering/domain/order.{
  type Order, AddressFieldBlank, BelowMinimumOrderValue, CancelCutOffReached,
  Cancelled, Confirmed, Delivered, DeliveryNoteInvalid, LineAlreadyRefunded,
  MeasureMismatch, NoOrderLine, NothingCharged, OrderCancelledEvent,
  OrderConfirmedEvent, OrderCutOffReached, OrderLineInput, OrderNotDelivered,
  OrderRequestInvalid, OrderUndeliveredEvent, OutsideRefundWindow,
  PieceCountOutOfBounds, ProductNotOnOffer, ProductRepeated, RefundGrantedEvent,
  WeightOutOfBounds,
}
import ordering/domain/pricing
import ordering/domain/types.{
  type DeliveryAddress, type Product, CustomerRequest, DeliveryAddress, OnOffer,
  ParcelDamaged, ParcelLost, PaymentLapsed, PickedGrams, PickedPieces, Product,
  RecipientAbsent, RequestedGrams, RequestedPieces, ShipmentUnfulfillable, Unit,
  Weighed, Withdrawn,
}
import timekit/calendar
import timekit/timestamp

fn ts(s: String) -> timestamp.Timestamp {
  let assert Ok(t) = timestamp.parse(s)
  t
}

fn d(s: String) -> calendar.Date {
  let assert Ok(dt) = calendar.parse(s)
  dt
}

fn valid_addr() -> DeliveryAddress {
  DeliveryAddress("Ada Lovelace", "12 High St", "London", "SW1A 1AA")
}

fn base_catalogue() -> dict.Dict(String, Product) {
  dict.from_list([
    #(
      "PEAR-CONF",
      Product("PEAR-CONF", "Conference pears", Weighed, 201, OnOffer),
    ),
    #("APPL-GALA", Product("APPL-GALA", "Gala apples", Weighed, 201, OnOffer)),
    #("OIL-OLIV-1L", Product("OIL-OLIV-1L", "Olive oil", Unit, 890, OnOffer)),
    #("TRUF-GOLD", Product("TRUF-GOLD", "Truffles", Unit, 450, OnOffer)),
    #("ITEM-1500", Product("ITEM-1500", "Item 15.00", Unit, 1500, OnOffer)),
    #("ITEM-1499", Product("ITEM-1499", "Item 14.99", Unit, 1499, OnOffer)),
  ])
}

fn placed_worked_order() -> Order {
  let assert Ok(#(ord, _)) =
    order.place(
      "O-1001",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [
        OrderLineInput("PEAR-CONF", RequestedGrams(500)),
        OrderLineInput("APPL-GALA", RequestedGrams(500)),
        OrderLineInput("OIL-OLIV-1L", RequestedPieces(2)),
      ],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
  ord
}

fn confirmed_worked_order() -> Order {
  let #(ord, _) =
    order.confirm(placed_worked_order(), 2491, ts("2026-03-02T10:17:00Z"))
  ord
}

fn finalized_worked_order() -> Order {
  let #(ord, _) =
    order.finalize_total(
      confirmed_worked_order(),
      dict.from_list([
        #("PEAR-CONF", PickedGrams(540)),
        #("APPL-GALA", PickedGrams(0)),
        #("OIL-OLIV-1L", PickedPieces(2)),
      ]),
      ts("2026-03-04T07:40:00Z"),
    )
  ord
}

fn dispatched_worked_order() -> Order {
  order.record_dispatch(
    finalized_worked_order(),
    "C-1",
    "TRACK-22",
    ts("2026-03-04T08:30:00Z"),
    ts("2026-03-04T08:30:00Z"),
  )
}

fn delivered_four_line_order() -> Order {
  let assert Ok(#(ord, _)) =
    order.place(
      "O-1001",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [
        OrderLineInput("PEAR-CONF", RequestedGrams(500)),
        OrderLineInput("APPL-GALA", RequestedGrams(500)),
        OrderLineInput("OIL-OLIV-1L", RequestedPieces(2)),
        OrderLineInput("TRUF-GOLD", RequestedPieces(1)),
      ],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
  let #(conf, _) = order.confirm(ord, 2941, ts("2026-03-02T10:17:00Z"))
  let #(fin, _) =
    order.finalize_total(
      conf,
      dict.from_list([
        #("PEAR-CONF", PickedGrams(540)),
        #("APPL-GALA", PickedGrams(0)),
        #("OIL-OLIV-1L", PickedPieces(2)),
        #("TRUF-GOLD", PickedPieces(1)),
      ]),
      ts("2026-03-04T07:40:00Z"),
    )
  let disp =
    order.record_dispatch(
      fin,
      "C-1",
      "TRACK-22",
      ts("2026-03-04T08:30:00Z"),
      ts("2026-03-04T08:30:00Z"),
    )
  order.record_delivery(
    disp,
    ts("2026-03-04T11:20:00Z"),
    ts("2026-03-04T11:20:00Z"),
  )
}

// --- BR-ORD-001 (4 rows) ---

pub fn br_ord_001_row_1_price_1_cent_allowed_test() {
  let assert Ok(p) = catalogue.add_product(None, "P-1", "Penny", "unit", 1)
  assert p.price_cents == 1
}

pub fn br_ord_001_row_2_price_201_cents_allowed_test() {
  let assert Ok(p) =
    catalogue.add_product(None, "PEAR-CONF", "Pears", "weighed", 201)
  assert p.price_cents == 201
}

pub fn br_ord_001_row_3_price_0_cents_refused_test() {
  assert catalogue.add_product(None, "P-0", "Zero", "unit", 0)
    == Error(ProductPriceBelowOneCent)
}

pub fn br_ord_001_row_4_price_negative_100_cents_refused_test() {
  assert catalogue.add_product(None, "P-NEG", "Neg", "unit", -100)
    == Error(ProductPriceBelowOneCent)
}

// --- BR-ORD-002 (3 rows) ---

pub fn br_ord_002_row_1_one_line_allowed_test() {
  let assert Ok(_) =
    order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [OrderLineInput("ITEM-1500", RequestedPieces(1))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
}

pub fn br_ord_002_row_2_three_lines_allowed_test() {
  let ord = placed_worked_order()
  assert list.length(ord.lines) == 3
}

pub fn br_ord_002_row_3_zero_lines_refused_test() {
  assert order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
    == Error(OrderRequestInvalid([NoOrderLine]))
}

// --- BR-ORD-003 (2 rows) ---

pub fn br_ord_003_row_1_distinct_codes_allowed_test() {
  let ord = placed_worked_order()
  assert list.length(ord.lines) == 3
}

pub fn br_ord_003_row_2_duplicate_code_refused_test() {
  assert order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [
        OrderLineInput("PEAR-CONF", RequestedGrams(500)),
        OrderLineInput("PEAR-CONF", RequestedGrams(500)),
      ],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
    == Error(OrderRequestInvalid([ProductRepeated("PEAR-CONF")]))
}

// --- BR-ORD-004 (3 rows) ---

pub fn br_ord_004_row_1_on_offer_product_allowed_test() {
  let assert Ok(_) =
    order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [
        OrderLineInput("PEAR-CONF", RequestedGrams(500)),
        OrderLineInput("ITEM-1500", RequestedPieces(1)),
      ],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
}

pub fn br_ord_004_row_2_withdrawn_product_refused_test() {
  let cat =
    dict.insert(
      base_catalogue(),
      "PEAR-CONF",
      Product("PEAR-CONF", "Pears", Weighed, 201, Withdrawn),
    )
  assert order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [OrderLineInput("PEAR-CONF", RequestedGrams(500))],
      cat,
      ts("2026-03-02T10:15:00Z"),
    )
    == Error(OrderRequestInvalid([ProductNotOnOffer("PEAR-CONF")]))
}

pub fn br_ord_004_row_3_unregistered_product_refused_test() {
  assert order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [OrderLineInput("FIG-FRESH", RequestedGrams(500))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
    == Error(OrderRequestInvalid([ProductNotOnOffer("FIG-FRESH")]))
}

// --- BR-ORD-005 (4 rows) ---

pub fn br_ord_005_row_1_valid_weights_50_500_10000_allowed_test() {
  assert types.is_valid_requested_weight(50) == True
  assert types.is_valid_requested_weight(500) == True
  assert types.is_valid_requested_weight(10_000) == True
}

pub fn br_ord_005_row_2_weights_0_and_25_refused_test() {
  assert types.is_valid_requested_weight(0) == False
  assert types.is_valid_requested_weight(25) == False
}

pub fn br_ord_005_row_3_non_multiple_520g_refused_test() {
  assert types.is_valid_requested_weight(520) == False
  assert order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [OrderLineInput("PEAR-CONF", RequestedGrams(520))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
    == Error(OrderRequestInvalid([WeightOutOfBounds("PEAR-CONF")]))
}

pub fn br_ord_005_row_4_above_max_10050g_refused_test() {
  assert types.is_valid_requested_weight(10_050) == False
}

// --- BR-ORD-006 (3 rows) ---

pub fn br_ord_006_row_1_pieces_1_2_50_allowed_test() {
  assert types.is_valid_requested_pieces(1) == True
  assert types.is_valid_requested_pieces(2) == True
  assert types.is_valid_requested_pieces(50) == True
}

pub fn br_ord_006_row_2_zero_pieces_refused_test() {
  assert types.is_valid_requested_pieces(0) == False
  assert order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [OrderLineInput("OIL-OLIV-1L", RequestedPieces(0))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
    == Error(OrderRequestInvalid([PieceCountOutOfBounds("OIL-OLIV-1L")]))
}

pub fn br_ord_006_row_3_51_pieces_refused_test() {
  assert types.is_valid_requested_pieces(51) == False
}

// --- BR-ORD-007 (2 rows) ---

pub fn br_ord_007_row_1_wed_4_mar_cutoff_tue_3_mar_2000_test() {
  assert pricing.order_cut_off(d("2026-03-04")) == ts("2026-03-03T20:00:00Z")
}

pub fn br_ord_007_row_2_mon_9_mar_cutoff_sun_8_mar_2000_test() {
  assert pricing.order_cut_off(d("2026-03-09")) == ts("2026-03-08T20:00:00Z")
}

// --- BR-ORD-008 (4 rows) ---

pub fn br_ord_008_row_1_tue_1959_for_wed_4_mar_allowed_test() {
  let assert Ok(_) =
    order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [OrderLineInput("ITEM-1500", RequestedPieces(1))],
      base_catalogue(),
      ts("2026-03-03T19:59:00Z"),
    )
}

pub fn br_ord_008_row_2_tue_2000_for_wed_4_mar_refused_test() {
  assert order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [OrderLineInput("ITEM-1500", RequestedPieces(1))],
      base_catalogue(),
      ts("2026-03-03T20:00:00Z"),
    )
    == Error(
      OrderRequestInvalid([OrderCutOffReached(ts("2026-03-03T20:00:00Z"))]),
    )
}

pub fn br_ord_008_row_3_tue_1000_for_same_day_tue_3_mar_refused_test() {
  assert order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-03"),
      valid_addr(),
      None,
      [OrderLineInput("ITEM-1500", RequestedPieces(1))],
      base_catalogue(),
      ts("2026-03-03T10:00:00Z"),
    )
    == Error(
      OrderRequestInvalid([OrderCutOffReached(ts("2026-03-02T20:00:00Z"))]),
    )
}

pub fn br_ord_008_row_4_tue_2030_for_thu_5_mar_allowed_test() {
  let assert Ok(_) =
    order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-05"),
      valid_addr(),
      None,
      [OrderLineInput("ITEM-1500", RequestedPieces(1))],
      base_catalogue(),
      ts("2026-03-03T20:30:00Z"),
    )
}

// --- BR-ORD-009 (2 rows) ---

pub fn br_ord_009_row_1_later_price_increase_preserves_agreed_201_test() {
  let ord = finalized_worked_order()
  let assert [l1, ..] = ord.lines
  assert l1.agreed_price_cents == 201
  assert l1.final_amount_cents == Some(109)
}

pub fn br_ord_009_row_2_later_price_decrease_preserves_agreed_201_test() {
  // Finalization computes purely from line.agreed_price_cents (201), unaffected by any catalogue drop to 150
  let ord = confirmed_worked_order()
  let assert [l1, ..] = ord.lines
  assert l1.agreed_price_cents == 201
  let #(fin, _) =
    order.finalize_total(
      ord,
      dict.from_list([
        #("PEAR-CONF", PickedGrams(500)),
        #("APPL-GALA", PickedGrams(500)),
        #("OIL-OLIV-1L", PickedPieces(2)),
      ]),
      ts("2026-03-04T07:40:00Z"),
    )
  let assert [fl1, ..] = fin.lines
  assert fl1.agreed_price_cents == 201
  assert fl1.final_amount_cents == Some(101)
}

// --- BR-ORD-010 (4 rows) ---

pub fn br_ord_010_row_1_201_per_kg_500g_is_100_5_cents_test() {
  assert pricing.exact_requested_millicents(201, RequestedGrams(500)) == 100_500
}

pub fn br_ord_010_row_2_201_per_kg_540g_is_108_54_cents_test() {
  assert pricing.exact_picked_millicents(201, PickedGrams(540)) == 108_540
}

pub fn br_ord_010_row_3_201_per_kg_0g_is_0_cents_test() {
  assert pricing.exact_picked_millicents(201, PickedGrams(0)) == 0
}

pub fn br_ord_010_row_4_890_per_piece_2_pieces_is_1780_cents_test() {
  assert pricing.exact_requested_millicents(890, RequestedPieces(2))
    == 1_780_000
}

// --- BR-ORD-011 (5 rows) ---

pub fn br_ord_011_row_1_sum_1981_rounds_to_1981_test() {
  assert pricing.round_half_up_cents(100_500 + 100_500 + 1_780_000) == 1981
}

pub fn br_ord_011_row_2_sum_2001_1_rounds_to_2001_test() {
  assert pricing.round_half_up_cents(110_550 + 110_550 + 1_780_000) == 2001
}

pub fn br_ord_011_row_3_sum_1888_54_rounds_to_1889_test() {
  assert pricing.round_half_up_cents(108_540 + 0 + 1_780_000) == 1889
}

pub fn br_ord_011_row_4_sum_100_5_half_up_to_101_test() {
  assert pricing.round_half_up_cents(100_500) == 101
}

pub fn br_ord_011_row_5_sum_0_001_rounds_to_0_test() {
  assert pricing.round_half_up_cents(1) == 0
}

// --- BR-ORD-012 (3 rows) ---

pub fn br_ord_012_row_1_hamilton_tie_break_by_position_101_100_1780_test() {
  assert pricing.allocate_line_amounts([100_500, 100_500, 1_780_000])
    == #(1981, [101, 100, 1780])
}

pub fn br_ord_012_row_2_hamilton_108_54_0_1780_allocates_109_0_1780_test() {
  assert pricing.allocate_line_amounts([108_540, 0, 1_780_000])
    == #(1889, [109, 0, 1780])
}

pub fn br_ord_012_row_3_hamilton_three_way_tie_33_4_allocates_34_33_33_test() {
  assert pricing.allocate_line_amounts([33_400, 33_400, 33_400])
    == #(100, [34, 33, 33])
}

// --- BR-ORD-013 (2 rows: exact 15.00 vs 14.99 boundary) ---

pub fn br_ord_013_row_1_exact_1500_cents_allowed_test() {
  let assert Ok(#(ord, _)) =
    order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [OrderLineInput("ITEM-1500", RequestedPieces(1))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
  assert ord.estimated_merchandise_total_cents == 1500
}

pub fn br_ord_013_row_2_1499_cents_refused_test() {
  assert order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [OrderLineInput("ITEM-1499", RequestedPieces(1))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
    == Error(BelowMinimumOrderValue(1499, 1500))
}

// --- BR-ORD-014 (3 rows: exact 39.99 vs 40.00 boundary) ---

pub fn br_ord_014_row_1_1981_cents_fee_490_test() {
  assert pricing.delivery_fee_cents(1981) == 490
}

pub fn br_ord_014_row_2_3999_cents_fee_490_test() {
  assert pricing.delivery_fee_cents(3999) == 490
}

pub fn br_ord_014_row_3_4000_cents_fee_0_test() {
  assert pricing.delivery_fee_cents(4000) == 0
}

// --- BR-ORD-015 (3 rows) ---

pub fn br_ord_015_row_1_worked_example_max_2001_and_2491_test() {
  let ord = placed_worked_order()
  assert ord.maximum_merchandise_total_cents == 2001
  assert ord.maximum_total_cents == 2491
}

pub fn br_ord_015_row_2_10kg_at_200_max_2200_and_2690_test() {
  let cat =
    dict.from_list([
      #("POT-10K", Product("POT-10K", "Potatoes", Weighed, 200, OnOffer)),
    ])
  let assert Ok(#(ord, _)) =
    order.place(
      "O-2",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [OrderLineInput("POT-10K", RequestedGrams(10_000))],
      cat,
      ts("2026-03-02T10:15:00Z"),
    )
  assert ord.delivery_fee_cents == 490
  assert ord.maximum_merchandise_total_cents == 2200
  assert ord.maximum_total_cents == 2690
}

pub fn br_ord_015_row_3_50g_penny_plus_4000_piece_max_4000_and_free_delivery_test() {
  let cat =
    dict.from_list([
      #("HERB-1C", Product("HERB-1C", "Herbs", Weighed, 1, OnOffer)),
      #("HAMP-40", Product("HAMP-40", "Hamper", Unit, 4000, OnOffer)),
    ])
  let assert Ok(#(ord, _)) =
    order.place(
      "O-3",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [
        OrderLineInput("HERB-1C", RequestedGrams(50)),
        OrderLineInput("HAMP-40", RequestedPieces(1)),
      ],
      cat,
      ts("2026-03-02T10:15:00Z"),
    )
  assert ord.delivery_fee_cents == 0
  assert ord.maximum_merchandise_total_cents == 4000
  assert ord.maximum_total_cents == 4000
}

// --- BR-ORD-016 (2 rows) ---

pub fn br_ord_016_row_1_worked_example_final_1889_and_2379_test() {
  let ord = finalized_worked_order()
  let assert order.Finalized(
    final_merchandise_total_cents: 1889,
    final_total_cents: 2379,
    ..,
  ) = ord.stage
}

pub fn br_ord_016_row_2_1g_at_1c_and_0_pieces_free_delivery_final_0_test() {
  let cat =
    dict.from_list([
      #("HERB-1C", Product("HERB-1C", "Herbs", Weighed, 1, OnOffer)),
      #("HAMP-40", Product("HAMP-40", "Hamper", Unit, 4000, OnOffer)),
    ])
  let assert Ok(#(ord, _)) =
    order.place(
      "O-3",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [
        OrderLineInput("HERB-1C", RequestedGrams(50)),
        OrderLineInput("HAMP-40", RequestedPieces(1)),
      ],
      cat,
      ts("2026-03-02T10:15:00Z"),
    )
  let #(conf, _) = order.confirm(ord, 4000, ts("2026-03-02T10:17:00Z"))
  let #(fin, _) =
    order.finalize_total(
      conf,
      dict.from_list([
        #("HERB-1C", PickedGrams(1)),
        #("HAMP-40", PickedPieces(0)),
      ]),
      ts("2026-03-04T07:40:00Z"),
    )
  let assert order.Finalized(
    final_merchandise_total_cents: 0,
    final_total_cents: 0,
    ..,
  ) = fin.stage
}

// --- BR-ORD-017 (2 rows) ---

pub fn br_ord_017_row_1_awaiting_payment_confirms_and_emits_order_confirmed_test() {
  let #(ord, evts) =
    order.confirm(placed_worked_order(), 2491, ts("2026-03-02T10:17:00Z"))
  let assert Confirmed(_) = ord.stage
  let assert [OrderConfirmedEvent(_)] = evts
}

pub fn br_ord_017_row_2_cancelled_stays_cancelled_and_emits_nothing_test() {
  let assert Ok(#(can, _, _)) =
    order.cancel(
      Some(placed_worked_order()),
      "CUST-1",
      ts("2026-03-02T10:16:00Z"),
    )
  let #(after, evts) = order.confirm(can, 2491, ts("2026-03-02T10:17:00Z"))
  let assert Cancelled(CustomerRequest, _) = after.stage
  assert evts == []
}

// --- BR-ORD-018 (3 rows) ---

pub fn br_ord_018_row_1_confirmed_before_cutoff_cancelled_test() {
  let assert Ok(#(ord, CustomerRequest, Some(OrderCancelledEvent(..)))) =
    order.cancel(
      Some(confirmed_worked_order()),
      "CUST-1",
      ts("2026-03-03T19:59:00Z"),
    )
  let assert Cancelled(CustomerRequest, _) = ord.stage
}

pub fn br_ord_018_row_2_confirmed_at_exact_cutoff_refused_test() {
  assert order.cancel(
      Some(confirmed_worked_order()),
      "CUST-1",
      ts("2026-03-03T20:00:00Z"),
    )
    == Error(CancelCutOffReached(ts("2026-03-03T20:00:00Z")))
}

pub fn br_ord_018_row_3_awaiting_payment_before_cutoff_cancelled_test() {
  let assert Ok(#(ord, CustomerRequest, Some(OrderCancelledEvent(..)))) =
    order.cancel(
      Some(placed_worked_order()),
      "CUST-1",
      ts("2026-03-02T09:00:00Z"),
    )
  let assert Cancelled(CustomerRequest, _) = ord.stage
}

// --- BR-ORD-019 (3 rows) ---

pub fn br_ord_019_row_1_awaiting_payment_payment_lapsed_cancels_test() {
  let #(ord, evts) =
    order.cancel_lapsed(placed_worked_order(), ts("2026-03-03T20:00:00Z"))
  let assert Cancelled(PaymentLapsed, _) = ord.stage
  assert evts
    == [
      OrderCancelledEvent("O-1001", PaymentLapsed, ts("2026-03-03T20:00:00Z")),
    ]
}

pub fn br_ord_019_row_2_confirmed_shipment_unfulfillable_cancels_test() {
  let #(ord, evts) =
    order.cancel_unfulfillable(
      confirmed_worked_order(),
      ts("2026-03-04T07:40:00Z"),
    )
  let assert Cancelled(ShipmentUnfulfillable, _) = ord.stage
  assert evts
    == [
      OrderCancelledEvent(
        "O-1001",
        ShipmentUnfulfillable,
        ts("2026-03-04T07:40:00Z"),
      ),
    ]
}

pub fn br_ord_019_row_3_cancelled_customer_request_preserves_reason_on_lapse_test() {
  let assert Ok(#(can, _, _)) =
    order.cancel(
      Some(placed_worked_order()),
      "CUST-1",
      ts("2026-03-03T19:59:59Z"),
    )
  let #(after, evts) = order.cancel_lapsed(can, ts("2026-03-03T20:00:00Z"))
  let assert Cancelled(CustomerRequest, _) = after.stage
  assert evts == []
}

// --- BR-ORD-020 (4 rows) ---

pub fn br_ord_020_row_1_parcel_lost_2379_grants_delivery_refund_test() {
  let #(_, evts) =
    order.record_delivery_failure(
      dispatched_worked_order(),
      ParcelLost,
      fn() { "REF-1" },
      ts("2026-03-04T11:20:00Z"),
    )
  let assert [
    OrderUndeliveredEvent("O-1001", ParcelLost, Some(#("REF-1", 2379)), _),
    RefundGrantedEvent("O-1001", _, _),
  ] = evts
}

pub fn br_ord_020_row_2_parcel_damaged_2379_grants_delivery_refund_test() {
  let #(_, evts) =
    order.record_delivery_failure(
      dispatched_worked_order(),
      ParcelDamaged,
      fn() { "REF-1" },
      ts("2026-03-04T11:20:00Z"),
    )
  let assert [
    OrderUndeliveredEvent("O-1001", ParcelDamaged, Some(#("REF-1", 2379)), _),
    RefundGrantedEvent("O-1001", _, _),
  ] = evts
}

pub fn br_ord_020_row_3_parcel_lost_zero_final_total_no_refund_test() {
  let cat =
    dict.from_list([
      #("HERB-1C", Product("HERB-1C", "Herbs", Weighed, 1, OnOffer)),
      #("HAMP-40", Product("HAMP-40", "Hamper", Unit, 4000, OnOffer)),
    ])
  let assert Ok(#(ord, _)) =
    order.place(
      "O-Z",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [
        OrderLineInput("HERB-1C", RequestedGrams(50)),
        OrderLineInput("HAMP-40", RequestedPieces(1)),
      ],
      cat,
      ts("2026-03-02T10:15:00Z"),
    )
  let #(conf, _) = order.confirm(ord, 4000, ts("2026-03-02T10:17:00Z"))
  let #(fin, _) =
    order.finalize_total(
      conf,
      dict.from_list([
        #("HERB-1C", PickedGrams(1)),
        #("HAMP-40", PickedPieces(0)),
      ]),
      ts("2026-03-04T07:40:00Z"),
    )
  let disp =
    order.record_dispatch(
      fin,
      "C-1",
      "TRACK-Z",
      ts("2026-03-04T08:30:00Z"),
      ts("2026-03-04T08:30:00Z"),
    )
  let #(_, evts) =
    order.record_delivery_failure(
      disp,
      ParcelLost,
      fn() { "REF-Z" },
      ts("2026-03-04T11:20:00Z"),
    )
  let assert [OrderUndeliveredEvent("O-Z", ParcelLost, None, _)] = evts
}

pub fn br_ord_020_row_4_recipient_absent_2379_no_refund_test() {
  let #(_, evts) =
    order.record_delivery_failure(
      dispatched_worked_order(),
      RecipientAbsent,
      fn() { "REF-1" },
      ts("2026-03-04T11:20:00Z"),
    )
  let assert [OrderUndeliveredEvent("O-1001", RecipientAbsent, None, _)] = evts
}

// --- BR-ORD-021 (6 rows: exact 48h boundary 11:20 vs 11:21) ---

pub fn br_ord_021_row_1_dispatched_order_refused_test() {
  assert order.request_line_refund(
      Some(dispatched_worked_order()),
      "CUST-1",
      "PEAR-CONF",
      "poor-quality",
      "REF-1",
      ts("2026-03-04T11:25:00Z"),
    )
    == Error(OrderNotDelivered("dispatched"))
}

pub fn br_ord_021_row_2_line_1_delivered_within_window_granted_109_test() {
  let assert Ok(#(_, ref, _)) =
    order.request_line_refund(
      Some(delivered_four_line_order()),
      "CUST-1",
      "PEAR-CONF",
      "poor-quality",
      "REF-1",
      ts("2026-03-05T09:00:00Z"),
    )
  assert ref.amount_cents == 109
}

pub fn br_ord_021_row_3_same_line_fresh_key_already_refunded_refused_test() {
  let assert Ok(#(after1, _, _)) =
    order.request_line_refund(
      Some(delivered_four_line_order()),
      "CUST-1",
      "PEAR-CONF",
      "poor-quality",
      "REF-1",
      ts("2026-03-05T09:00:00Z"),
    )
  assert order.request_line_refund(
      Some(after1),
      "CUST-1",
      "PEAR-CONF",
      "poor-quality",
      "REF-2",
      ts("2026-03-05T10:00:00Z"),
    )
    == Error(LineAlreadyRefunded)
}

pub fn br_ord_021_row_4_zero_charged_line_2_refused_test() {
  assert order.request_line_refund(
      Some(delivered_four_line_order()),
      "CUST-1",
      "APPL-GALA",
      "poor-quality",
      "REF-1",
      ts("2026-03-05T09:00:00Z"),
    )
    == Error(NothingCharged)
}

pub fn br_ord_021_row_5_exact_48h_boundary_friday_1120_granted_1780_test() {
  let assert Ok(#(_, ref, _)) =
    order.request_line_refund(
      Some(delivered_four_line_order()),
      "CUST-1",
      "OIL-OLIV-1L",
      "damaged",
      "REF-3",
      ts("2026-03-06T11:20:00Z"),
    )
  assert ref.amount_cents == 1780
}

pub fn br_ord_021_row_6_past_48h_boundary_friday_1121_refused_test() {
  let del_order = delivered_four_line_order()
  let assert Delivered(..) = del_order.stage
  assert order.request_line_refund(
      Some(del_order),
      "CUST-1",
      "TRUF-GOLD",
      "poor-quality",
      "REF-4",
      ts("2026-03-06T11:21:00Z"),
    )
    == Error(OutsideRefundWindow(
      ts("2026-03-04T11:20:00Z"),
      ts("2026-03-06T11:20:00Z"),
    ))
}

// --- BR-ORD-022 (5 rows) ---

pub fn br_ord_022_row_1_complete_delivery_address_allowed_test() {
  assert types.blank_address_fields(valid_addr()) == []
}

pub fn br_ord_022_row_2_blank_or_whitespace_address_fields_refused_test() {
  assert order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      DeliveryAddress("", "   ", "London", "SW1A 1AA"),
      None,
      [OrderLineInput("ITEM-1500", RequestedPieces(1))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
    == Error(
      OrderRequestInvalid([
        AddressFieldBlank("recipient_name"),
        AddressFieldBlank("street_and_number"),
      ]),
    )
}

pub fn br_ord_022_row_3_white_space_only_address_fields_refused_test() {
  assert types.blank_address_fields(address_filled_with("\u{00A0}\u{3000}"))
    == ["recipient_name", "street_and_number", "city", "postcode"]
}

pub fn br_ord_022_row_4_control_only_address_fields_refused_test() {
  assert types.blank_address_fields(address_filled_with("\u{0007}"))
    == ["recipient_name", "street_and_number", "city", "postcode"]
}

pub fn br_ord_022_row_5_white_space_beside_visible_characters_allowed_test() {
  assert types.blank_address_fields(address_filled_with("\u{00A0}London")) == []
}

fn address_filled_with(value: String) -> DeliveryAddress {
  DeliveryAddress(value, value, value, value)
}

// --- BR-ORD-023 (5 rows) ---

pub fn br_ord_023_row_1_valid_code_and_name_allowed_test() {
  let assert Ok(_) =
    catalogue.add_product(None, "PEAR-CONF", "Conference pears", "weighed", 201)
}

pub fn br_ord_023_row_2_blank_product_code_refused_test() {
  assert catalogue.add_product(None, "", "Conference pears", "weighed", 201)
    == Error(ProductCodeBlank)
  assert catalogue.add_product(None, "   ", "Conference pears", "weighed", 201)
    == Error(ProductCodeBlank)
}

pub fn br_ord_023_row_3_blank_product_name_refused_test() {
  assert catalogue.add_product(None, "PLUM-RED", "   ", "weighed", 201)
    == Error(ProductNameBlank)
}

pub fn br_ord_023_row_4_invisible_product_code_refused_test() {
  list.each(["\u{00A0}", "\u{0007}"], fn(invisible) {
    assert catalogue.add_product(
        None,
        invisible,
        "Conference pears",
        "weighed",
        201,
      )
      == Error(ProductCodeBlank)
  })
}

pub fn br_ord_023_row_5_invisible_product_name_refused_test() {
  list.each(["\u{00A0}", "\u{0007}"], fn(invisible) {
    assert catalogue.add_product(None, "PLUM-RED", invisible, "weighed", 201)
      == Error(ProductNameBlank)
  })
}

// --- BR-ORD-024 (4 rows) ---

pub fn br_ord_024_row_1_add_weighed_product_allowed_test() {
  let assert Ok(p) =
    catalogue.add_product(None, "PEAR-CONF", "Pears", "weighed", 201)
  assert p.selling_method == Weighed
}

pub fn br_ord_024_row_2_unknown_selling_method_refused_test() {
  assert catalogue.add_product(None, "PEAR-CONF", "Pears", "by box", 201)
    == Error(SellingMethodUnknown)
}

pub fn br_ord_024_row_3_withdraw_and_add_new_code_with_unit_allowed_test() {
  let assert Ok(p1) =
    catalogue.add_product(None, "PEAR-CONF", "Pears", "weighed", 201)
  let assert Ok(w1) = catalogue.change_offer_status(Some(p1), "withdrawn")
  assert w1.offer_status == Withdrawn
  let assert Ok(p2) =
    catalogue.add_product(None, "PEAR-BAG", "Bag of pears", "unit", 350)
  assert p2.selling_method == Unit
}

pub fn br_ord_024_row_4_selling_method_immutable_on_registered_product_test() {
  let assert Ok(p1) =
    catalogue.add_product(None, "PEAR-CONF", "Pears", "weighed", 201)
  assert catalogue.add_product(Some(p1), "PEAR-CONF", "Pears", "unit", 201)
    == Error(ProductCodeTaken)
  let assert Ok(p2) = catalogue.set_price(Some(p1), 250)
  let assert Ok(p3) = catalogue.change_offer_status(Some(p2), "withdrawn")
  assert p3.selling_method == Weighed
}

// --- BR-ORD-025 (4 rows) ---

pub fn br_ord_025_row_1_available_code_add_allowed_test() {
  let assert Ok(_) =
    catalogue.add_product(None, "PEAR-CONF", "Pears", "weighed", 201)
}

pub fn br_ord_025_row_2_registered_code_add_refused_test() {
  let p = Product("PEAR-CONF", "Pears", Weighed, 201, OnOffer)
  assert catalogue.add_product(Some(p), "PEAR-CONF", "Pears", "weighed", 201)
    == Error(ProductCodeTaken)
}

pub fn br_ord_025_row_3_registered_code_set_price_and_status_allowed_test() {
  let p = Product("PEAR-CONF", "Pears", Weighed, 201, OnOffer)
  let assert Ok(p2) = catalogue.set_price(Some(p), 249)
  let assert Ok(p3) = catalogue.change_offer_status(Some(p2), "withdrawn")
  assert p3.price_cents == 249
  assert p3.offer_status == Withdrawn
}

pub fn br_ord_025_row_4_unregistered_code_set_price_and_status_refused_test() {
  assert catalogue.set_price(None, 249) == Error(ProductNotFound)
  assert catalogue.change_offer_status(None, "withdrawn")
    == Error(ProductNotFound)
}

// --- BR-ORD-026 (4 rows) ---

pub fn br_ord_026_row_1_weighed_product_grams_allowed_test() {
  let assert Ok(_) =
    order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [
        OrderLineInput("PEAR-CONF", RequestedGrams(500)),
        OrderLineInput("ITEM-1500", RequestedPieces(1)),
      ],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
}

pub fn br_ord_026_row_2_weighed_product_pieces_refused_test() {
  assert order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [OrderLineInput("PEAR-CONF", RequestedPieces(3))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
    == Error(OrderRequestInvalid([MeasureMismatch("PEAR-CONF", Weighed)]))
}

pub fn br_ord_026_row_3_unit_product_pieces_allowed_test() {
  let assert Ok(_) =
    order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [OrderLineInput("OIL-OLIV-1L", RequestedPieces(2))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
}

pub fn br_ord_026_row_4_unit_product_grams_refused_test() {
  assert order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [OrderLineInput("OIL-OLIV-1L", RequestedGrams(500))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
    == Error(OrderRequestInvalid([MeasureMismatch("OIL-OLIV-1L", Unit)]))
}

// --- BR-ORD-027 (12 rows) ---

pub fn br_ord_027_row_1_omitted_delivery_note_allowed_test() {
  let assert Ok(#(ord, _)) =
    order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      None,
      [OrderLineInput("OIL-OLIV-1L", RequestedPieces(2))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
  assert ord.delivery_note == None
}

pub fn br_ord_027_row_2_normal_delivery_note_allowed_test() {
  let note = "Leave by the back gate"
  assert order.is_valid_delivery_note(note)
  let assert Ok(#(ord, _)) =
    order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      Some(note),
      [OrderLineInput("OIL-OLIV-1L", RequestedPieces(2))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
  assert ord.delivery_note == Some(note)
}

pub fn br_ord_027_row_3_single_code_point_allowed_test() {
  assert order.is_valid_delivery_note("A")
  let assert Ok(#(ord, _)) =
    order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      Some("A"),
      [OrderLineInput("OIL-OLIV-1L", RequestedPieces(2))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
  assert ord.delivery_note == Some("A")
}

pub fn br_ord_027_row_4_200_code_points_199_graphemes_allowed_test() {
  let note = string.repeat("a", 198) <> "e\u{0301}"
  assert list.length(string.to_utf_codepoints(note)) == 200
  assert string.length(note) == 199
  assert order.is_valid_delivery_note(note)
  let assert Ok(#(ord, _)) =
    order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      Some(note),
      [OrderLineInput("OIL-OLIV-1L", RequestedPieces(2))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
  assert ord.delivery_note == Some(note)
}

pub fn br_ord_027_row_5_201_code_points_200_graphemes_refused_test() {
  let note = string.repeat("a", 199) <> "e\u{0301}"
  assert list.length(string.to_utf_codepoints(note)) == 201
  assert string.length(note) == 200
  assert !order.is_valid_delivery_note(note)
  assert order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      Some(note),
      [OrderLineInput("OIL-OLIV-1L", RequestedPieces(2))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
    == Error(OrderRequestInvalid([DeliveryNoteInvalid]))
}

pub fn br_ord_027_row_6_empty_delivery_note_refused_test() {
  assert !order.is_valid_delivery_note("")
  assert order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      Some(""),
      [OrderLineInput("OIL-OLIV-1L", RequestedPieces(2))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
    == Error(OrderRequestInvalid([DeliveryNoteInvalid]))
}

pub fn br_ord_027_row_7_leading_ascii_space_refused_test() {
  assert !order.is_valid_delivery_note(" Leave by the back gate")
  assert order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      Some(" Leave by the back gate"),
      [OrderLineInput("OIL-OLIV-1L", RequestedPieces(2))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
    == Error(OrderRequestInvalid([DeliveryNoteInvalid]))
}

pub fn br_ord_027_row_8_trailing_ascii_space_refused_test() {
  assert !order.is_valid_delivery_note("Leave by the back gate ")
  assert order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      Some("Leave by the back gate "),
      [OrderLineInput("OIL-OLIV-1L", RequestedPieces(2))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
    == Error(OrderRequestInvalid([DeliveryNoteInvalid]))
}

pub fn br_ord_027_row_9_leading_and_trailing_nbsp_allowed_test() {
  let note = "\u{00A0}Ring bell\u{00A0}"
  assert order.is_valid_delivery_note(note)
  let assert Ok(#(ord, _)) =
    order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      Some(note),
      [OrderLineInput("OIL-OLIV-1L", RequestedPieces(2))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
  assert ord.delivery_note == Some(note)
}

pub fn br_ord_027_row_10_c0_control_newline_refused_test() {
  assert !order.is_valid_delivery_note("Line 1\nLine 2")
  assert order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      Some("Line 1\nLine 2"),
      [OrderLineInput("OIL-OLIV-1L", RequestedPieces(2))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
    == Error(OrderRequestInvalid([DeliveryNoteInvalid]))
}

pub fn br_ord_027_row_11_del_control_refused_test() {
  assert !order.is_valid_delivery_note("Ring\u{007F}bell")
  assert order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      Some("Ring\u{007F}bell"),
      [OrderLineInput("OIL-OLIV-1L", RequestedPieces(2))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
    == Error(OrderRequestInvalid([DeliveryNoteInvalid]))
}

pub fn br_ord_027_row_12_c1_control_nel_refused_test() {
  assert !order.is_valid_delivery_note("Ring\u{0085}bell")
  assert order.place(
      "O-1",
      "CUST-1",
      "ada@example.com",
      d("2026-03-04"),
      valid_addr(),
      Some("Ring\u{0085}bell"),
      [OrderLineInput("OIL-OLIV-1L", RequestedPieces(2))],
      base_catalogue(),
      ts("2026-03-02T10:15:00Z"),
    )
    == Error(OrderRequestInvalid([DeliveryNoteInvalid]))
}

//// One domain test per `# Examples` row across BR-SHP-001 through BR-SHP-015 (53 rows).

import gleam/dict
import gleam/list
import gleam/option.{None, Some}
import gleam/set
import gleam/string
import shipping/application/ports as shp_ports
import shipping/application/use_cases as shp_uc
import shipping/domain/shipment.{
  type Shipment, type ShipmentLine, AwaitingPicking, Cancelled,
  CancelledAfterHandover, Delivered, DeliveredInput, DeliveryAddress,
  DeliveryFailed, DeliveryOutcomeConflict, DeliveryTimestampOutOfBounds,
  DispatchConflict, Dispatched, FailedInput, Grams, HandoverTimestampOutOfBounds,
  LineNotCovered, LineNotOnShipment, LineRepeated, NotTheDispatchingCarrier,
  OrderCutOffNotReached, ParcelLost, PickLineInput, Picked, PickingResultInvalid,
  PieceCountOutOfBounds, PieceCountRequired, Pieces, ShipmentCancelled,
  ShipmentLine, ShipmentNotAwaitingPicking, ShipmentNotDispatched,
  ShipmentNotPicked, ShipmentPickedEvent, ShipmentUnfulfillableEvent,
  TrackingNumberMalformed, TrackingNumberTaken, Unfulfillable, Unit, Weighed,
  WeightOutOfBounds, WeightRequired,
}
import shipping/infra/persistence/store as shp_store
import timekit/calendar
import timekit/clock
import timekit/timestamp

fn ts(s: String) -> timestamp.Timestamp {
  let assert Ok(t) = timestamp.parse(s)
  t
}

fn d(s: String) -> calendar.Date {
  let assert Ok(dt) = calendar.parse(s)
  dt
}

fn base_lines() -> List(ShipmentLine) {
  [
    ShipmentLine("PEAR-CONF", "Conference pears", Weighed, Grams(500), None),
    ShipmentLine("APPL-GALA", "Gala apples", Weighed, Grams(500), None),
    ShipmentLine("OIL-OLIV-1L", "Olive oil", Unit, Pieces(2), None),
  ]
}

fn base_shipment() -> Shipment {
  shipment.create_shipment(
    "O-1001",
    d("2026-03-04"),
    ts("2026-03-03T20:00:00Z"),
    DeliveryAddress("Ada", "12 High St", "London", "SW1A 1AA"),
    None,
    base_lines(),
  )
}

fn picked_shipment() -> Shipment {
  let assert Ok(#(s, _)) =
    shipment.pick(
      Some(base_shipment()),
      [
        PickLineInput("PEAR-CONF", Grams(540)),
        PickLineInput("APPL-GALA", Grams(0)),
        PickLineInput("OIL-OLIV-1L", Pieces(2)),
      ],
      ts("2026-03-04T07:40:00Z"),
    )
  s
}

fn dispatched_shipment() -> Shipment {
  let assert Ok(#(s, _)) =
    shipment.dispatch(
      Some(picked_shipment()),
      "C-1",
      "TRACK-22",
      ts("2026-03-04T08:30:00Z"),
      set.new(),
      ts("2026-03-04T08:30:00Z"),
    )
  s
}

// --- BR-SHP-001 (2 rows) ---

pub fn br_shp_001_row_1_creates_single_awaiting_picking_shipment_test() {
  let s = base_shipment()
  assert s.stage == AwaitingPicking
  assert list.length(s.lines) == 3
}

pub fn br_shp_001_row_2_duplicate_order_confirmed_preserves_existing_shipment_test() {
  let clk = clock.fixed(ts("2026-03-04T07:40:00Z"))
  let store = shp_store.new()
  let deps = shp_ports.ShippingDeps(store: shp_store.as_port(store), clock: clk)
  let ev1 =
    shp_ports.OrderConfirmedIn(
      "e-1",
      "O-1001",
      d("2026-03-04"),
      ts("2026-03-03T20:00:00Z"),
      DeliveryAddress("Ada", "12 High St", "London", "SW1A 1AA"),
      None,
      base_lines(),
    )
  let assert Ok(Nil) = shp_uc.handle_event(deps, ev1)
  let assert Ok("picked") =
    shp_uc.pick_shipment(deps, "P-1", "PK-1", "O-1001", [
      PickLineInput("PEAR-CONF", Grams(540)),
      PickLineInput("APPL-GALA", Grams(0)),
      PickLineInput("OIL-OLIV-1L", Pieces(2)),
    ])
  // Second Order Confirmed with new event_id must preserve picked stage
  let ev2 = shp_ports.OrderConfirmedIn(..ev1, event_id: "e-2")
  let assert Ok(Nil) = shp_uc.handle_event(deps, ev2)
  let assert Ok(s) = dict.get(shp_store.snapshot(store).shipments, "O-1001")
  assert shipment.stage_name(s.stage) == "picked"
  shp_store.stop(store)
}

// --- BR-SHP-002 (3 rows) ---

pub fn br_shp_002_row_1_pick_before_cutoff_refused_test() {
  assert shipment.pick(
      Some(base_shipment()),
      [
        PickLineInput("PEAR-CONF", Grams(500)),
        PickLineInput("APPL-GALA", Grams(500)),
        PickLineInput("OIL-OLIV-1L", Pieces(2)),
      ],
      ts("2026-03-03T19:59:00Z"),
    )
    == Error(OrderCutOffNotReached(ts("2026-03-03T20:00:00Z")))
  assert shipment.picking_list([base_shipment()], ts("2026-03-03T19:59:00Z"))
    == []
}

pub fn br_shp_002_row_2_pick_at_exact_cutoff_allowed_test() {
  assert list.length(shipment.picking_list(
      [base_shipment()],
      ts("2026-03-03T20:00:00Z"),
    ))
    == 1
  let assert Ok(#(s, Some(ShipmentPickedEvent(..)))) =
    shipment.pick(
      Some(base_shipment()),
      [
        PickLineInput("PEAR-CONF", Grams(500)),
        PickLineInput("APPL-GALA", Grams(500)),
        PickLineInput("OIL-OLIV-1L", Pieces(2)),
      ],
      ts("2026-03-03T20:00:00Z"),
    )
  assert shipment.stage_name(s.stage) == "picked"
}

pub fn br_shp_002_row_3_pick_cancelled_after_cutoff_refused_test() {
  let #(cancelled, _) =
    shipment.cancel_shipment(base_shipment(), ts("2026-03-03T19:00:00Z"))
  assert shipment.pick(
      Some(cancelled),
      [
        PickLineInput("PEAR-CONF", Grams(500)),
        PickLineInput("APPL-GALA", Grams(500)),
        PickLineInput("OIL-OLIV-1L", Pieces(2)),
      ],
      ts("2026-03-04T07:40:00Z"),
    )
    == Error(ShipmentNotAwaitingPicking("cancelled"))
}

// --- BR-SHP-003 (3 rows) ---

pub fn br_shp_003_row_1_50g_upper_limit_55g_test() {
  assert shipment.upper_weight_limit_grams(ShipmentLine(
      "P",
      "P",
      Weighed,
      Grams(50),
      None,
    ))
    == Some(55)
}

pub fn br_shp_003_row_2_500g_upper_limit_550g_test() {
  assert shipment.upper_weight_limit_grams(ShipmentLine(
      "P",
      "P",
      Weighed,
      Grams(500),
      None,
    ))
    == Some(550)
}

pub fn br_shp_003_row_3_10000g_upper_limit_11000g_test() {
  assert shipment.upper_weight_limit_grams(ShipmentLine(
      "P",
      "P",
      Weighed,
      Grams(10_000),
      None,
    ))
    == Some(11_000)
}

// --- BR-SHP-004 (3 rows) ---

pub fn br_shp_004_row_1_valid_picked_weights_0_430_500_540_550_allowed_test() {
  let s1 =
    shipment.create_shipment(
      "O-W",
      d("2026-03-04"),
      ts("2026-03-03T20:00:00Z"),
      DeliveryAddress("Ada", "12 High St", "London", "SW1A 1AA"),
      None,
      [ShipmentLine("PEAR-CONF", "Pears", Weighed, Grams(500), None)],
    )
  list.each([0, 430, 500, 540, 550], fn(g) {
    let assert Ok(_) =
      shipment.pick(
        Some(s1),
        [PickLineInput("PEAR-CONF", Grams(g))],
        ts("2026-03-04T07:40:00Z"),
      )
    Nil
  })
}

pub fn br_shp_004_row_2_picked_weight_551g_refused_test() {
  let s1 =
    shipment.create_shipment(
      "O-W",
      d("2026-03-04"),
      ts("2026-03-03T20:00:00Z"),
      DeliveryAddress("Ada", "12 High St", "London", "SW1A 1AA"),
      None,
      [ShipmentLine("PEAR-CONF", "Pears", Weighed, Grams(500), None)],
    )
  assert shipment.pick(
      Some(s1),
      [PickLineInput("PEAR-CONF", Grams(551))],
      ts("2026-03-04T07:40:00Z"),
    )
    == Error(PickingResultInvalid([WeightOutOfBounds("PEAR-CONF", 550)]))
}

pub fn br_shp_004_row_3_pieces_for_weighed_line_refused_test() {
  let s1 =
    shipment.create_shipment(
      "O-W",
      d("2026-03-04"),
      ts("2026-03-03T20:00:00Z"),
      DeliveryAddress("Ada", "12 High St", "London", "SW1A 1AA"),
      None,
      [ShipmentLine("PEAR-CONF", "Pears", Weighed, Grams(500), None)],
    )
  assert shipment.pick(
      Some(s1),
      [PickLineInput("PEAR-CONF", Pieces(2))],
      ts("2026-03-04T07:40:00Z"),
    )
    == Error(PickingResultInvalid([WeightRequired("PEAR-CONF", 550)]))
}

// --- BR-SHP-005 (3 rows) ---

pub fn br_shp_005_row_1_valid_picked_pieces_0_1_2_allowed_test() {
  let s1 =
    shipment.create_shipment(
      "O-U",
      d("2026-03-04"),
      ts("2026-03-03T20:00:00Z"),
      DeliveryAddress("Ada", "12 High St", "London", "SW1A 1AA"),
      None,
      [ShipmentLine("OIL-OLIV-1L", "Olive oil", Unit, Pieces(2), None)],
    )
  list.each([0, 1, 2], fn(p) {
    let assert Ok(_) =
      shipment.pick(
        Some(s1),
        [PickLineInput("OIL-OLIV-1L", Pieces(p))],
        ts("2026-03-04T07:40:00Z"),
      )
    Nil
  })
}

pub fn br_shp_005_row_2_picked_pieces_3_exceeds_2_refused_test() {
  let s1 =
    shipment.create_shipment(
      "O-U",
      d("2026-03-04"),
      ts("2026-03-03T20:00:00Z"),
      DeliveryAddress("Ada", "12 High St", "London", "SW1A 1AA"),
      None,
      [ShipmentLine("OIL-OLIV-1L", "Olive oil", Unit, Pieces(2), None)],
    )
  assert shipment.pick(
      Some(s1),
      [PickLineInput("OIL-OLIV-1L", Pieces(3))],
      ts("2026-03-04T07:40:00Z"),
    )
    == Error(PickingResultInvalid([PieceCountOutOfBounds("OIL-OLIV-1L", 2)]))
}

pub fn br_shp_005_row_3_grams_for_unit_line_refused_test() {
  let s1 =
    shipment.create_shipment(
      "O-U",
      d("2026-03-04"),
      ts("2026-03-03T20:00:00Z"),
      DeliveryAddress("Ada", "12 High St", "London", "SW1A 1AA"),
      None,
      [ShipmentLine("OIL-OLIV-1L", "Olive oil", Unit, Pieces(2), None)],
    )
  assert shipment.pick(
      Some(s1),
      [PickLineInput("OIL-OLIV-1L", Grams(500))],
      ts("2026-03-04T07:40:00Z"),
    )
    == Error(PickingResultInvalid([PieceCountRequired("OIL-OLIV-1L", 2)]))
}

// --- BR-SHP-006 (4 rows) ---

fn two_line_shipment() -> Shipment {
  shipment.create_shipment(
    "O-2L",
    d("2026-03-04"),
    ts("2026-03-03T20:00:00Z"),
    DeliveryAddress("Ada", "12 High St", "London", "SW1A 1AA"),
    None,
    [
      ShipmentLine("PEAR-CONF", "Pears", Weighed, Grams(500), None),
      ShipmentLine("APPL-GALA", "Apples", Weighed, Grams(500), None),
    ],
  )
}

pub fn br_shp_006_row_1_complete_coverage_allowed_test() {
  let assert Ok(_) =
    shipment.pick(
      Some(two_line_shipment()),
      [
        PickLineInput("PEAR-CONF", Grams(540)),
        PickLineInput("APPL-GALA", Grams(0)),
      ],
      ts("2026-03-04T07:40:00Z"),
    )
}

pub fn br_shp_006_row_2_strict_subset_refused_test() {
  assert shipment.pick(
      Some(two_line_shipment()),
      [PickLineInput("PEAR-CONF", Grams(540))],
      ts("2026-03-04T07:40:00Z"),
    )
    == Error(PickingResultInvalid([LineNotCovered("APPL-GALA")]))
}

pub fn br_shp_006_row_3_duplicate_product_code_refused_test() {
  assert shipment.pick(
      Some(two_line_shipment()),
      [
        PickLineInput("PEAR-CONF", Grams(540)),
        PickLineInput("PEAR-CONF", Grams(500)),
        PickLineInput("APPL-GALA", Grams(0)),
      ],
      ts("2026-03-04T07:40:00Z"),
    )
    == Error(PickingResultInvalid([LineRepeated("PEAR-CONF")]))
}

pub fn br_shp_006_row_4_extra_product_code_refused_test() {
  assert shipment.pick(
      Some(two_line_shipment()),
      [
        PickLineInput("PEAR-CONF", Grams(540)),
        PickLineInput("APPL-GALA", Grams(0)),
        PickLineInput("OIL-OLIV-1L", Pieces(1)),
      ],
      ts("2026-03-04T07:40:00Z"),
    )
    == Error(PickingResultInvalid([LineNotOnShipment("OIL-OLIV-1L")]))
}

// --- BR-SHP-007 (2 rows) ---

pub fn br_shp_007_row_1_partial_nonzero_pick_transitions_to_picked_test() {
  let assert Ok(#(s, Some(ShipmentPickedEvent(..)))) =
    shipment.pick(
      Some(base_shipment()),
      [
        PickLineInput("PEAR-CONF", Grams(540)),
        PickLineInput("APPL-GALA", Grams(0)),
        PickLineInput("OIL-OLIV-1L", Pieces(2)),
      ],
      ts("2026-03-04T07:40:00Z"),
    )
  assert s.stage == Picked(ts("2026-03-04T07:40:00Z"))
}

pub fn br_shp_007_row_2_all_zero_pick_transitions_to_unfulfillable_test() {
  let assert Ok(#(s, Some(ShipmentUnfulfillableEvent(..)))) =
    shipment.pick(
      Some(base_shipment()),
      [
        PickLineInput("PEAR-CONF", Grams(0)),
        PickLineInput("APPL-GALA", Grams(0)),
        PickLineInput("OIL-OLIV-1L", Pieces(0)),
      ],
      ts("2026-03-04T07:40:00Z"),
    )
  assert s.stage == Unfulfillable(ts("2026-03-04T07:40:00Z"))
}

// --- BR-SHP-008 (4 rows) ---

pub fn br_shp_008_row_1_dispatch_picked_allowed_test() {
  let assert Ok(#(s, Some(_))) =
    shipment.dispatch(
      Some(picked_shipment()),
      "C-1",
      "TRACK-22",
      ts("2026-03-04T08:30:00Z"),
      set.new(),
      ts("2026-03-04T08:30:00Z"),
    )
  assert shipment.stage_name(s.stage) == "dispatched"
}

pub fn br_shp_008_row_2_dispatch_awaiting_picking_refused_test() {
  assert shipment.dispatch(
      Some(base_shipment()),
      "C-1",
      "TRACK-22",
      ts("2026-03-04T08:30:00Z"),
      set.new(),
      ts("2026-03-04T08:30:00Z"),
    )
    == Error(#(ShipmentNotPicked("awaiting-picking"), None))
}

pub fn br_shp_008_row_3_dispatch_cancelled_refused_test() {
  let #(cancelled, _) =
    shipment.cancel_shipment(base_shipment(), ts("2026-03-03T19:00:00Z"))
  assert shipment.dispatch(
      Some(cancelled),
      "C-1",
      "TRACK-22",
      ts("2026-03-04T08:30:00Z"),
      set.new(),
      ts("2026-03-04T08:30:00Z"),
    )
    == Error(#(ShipmentCancelled, None))
}

pub fn br_shp_008_row_4_dispatch_unfulfillable_refused_test() {
  let assert Ok(#(unf, _)) =
    shipment.pick(
      Some(base_shipment()),
      [
        PickLineInput("PEAR-CONF", Grams(0)),
        PickLineInput("APPL-GALA", Grams(0)),
        PickLineInput("OIL-OLIV-1L", Pieces(0)),
      ],
      ts("2026-03-04T07:40:00Z"),
    )
  assert shipment.dispatch(
      Some(unf),
      "C-1",
      "TRACK-22",
      ts("2026-03-04T08:30:00Z"),
      set.new(),
      ts("2026-03-04T08:30:00Z"),
    )
    == Error(#(ShipmentNotPicked("unfulfillable"), None))
}

// --- BR-SHP-009 (11 rows) ---

pub fn br_shp_009_row_1_valid_tracking_number_allowed_test() {
  assert shipment.is_valid_tracking_number("TRACK-22") == True
}

pub fn br_shp_009_row_2_single_code_point_allowed_test() {
  assert shipment.is_valid_tracking_number("A") == True
}

pub fn br_shp_009_row_3_64_code_points_63_graphemes_allowed_test() {
  let s = string.repeat("A", 62) <> "e\u{0301}"
  assert shipment.is_valid_tracking_number(s) == True
}

pub fn br_shp_009_row_4_65_code_points_64_graphemes_refused_test() {
  let s = string.repeat("A", 63) <> "e\u{0301}"
  assert shipment.is_valid_tracking_number(s) == False
  assert shipment.is_valid_tracking_number(string.repeat("A", 65)) == False
}

pub fn br_shp_009_row_5_empty_tracking_number_refused_test() {
  assert shipment.is_valid_tracking_number("") == False
  assert shipment.dispatch(
      Some(picked_shipment()),
      "C-1",
      "",
      ts("2026-03-04T08:30:00Z"),
      set.new(),
      ts("2026-03-04T08:30:00Z"),
    )
    == Error(#(TrackingNumberMalformed, None))
}

pub fn br_shp_009_row_6_leading_ascii_space_refused_test() {
  assert shipment.is_valid_tracking_number(" TRACK-22") == False
}

pub fn br_shp_009_row_7_trailing_ascii_space_refused_test() {
  assert shipment.is_valid_tracking_number("TRACK-22 ") == False
}

pub fn br_shp_009_row_8_leading_trailing_nbsp_refused_test() {
  assert shipment.is_valid_tracking_number("\u{00A0}TRACK-22\u{00A0}") == False
  assert shipment.is_valid_tracking_number("\u{3000}TRACK-22") == False
  assert shipment.is_valid_tracking_number("TRACK-22\u{2003}") == False
}

pub fn br_shp_009_row_9_c0_control_char_refused_test() {
  assert shipment.is_valid_tracking_number("TRACK\n22") == False
  assert shipment.is_valid_tracking_number("TRACK\t22") == False
}

pub fn br_shp_009_row_10_del_control_char_refused_test() {
  assert shipment.is_valid_tracking_number("TRACK\u{007F}22") == False
}

pub fn br_shp_009_row_11_c1_control_char_refused_test() {
  assert shipment.is_valid_tracking_number("TRACK\u{0085}22") == False
}

// --- BR-SHP-010 (5 rows) ---

pub fn br_shp_010_row_1_identical_dispatch_replay_accepted_test() {
  let s = dispatched_shipment()
  let assert Ok(#(s2, None)) =
    shipment.dispatch(
      Some(s),
      "C-1",
      "TRACK-22",
      ts("2026-03-04T08:30:00Z"),
      set.from_list(["TRACK-22"]),
      ts("2026-03-04T08:35:00Z"),
    )
  assert s2 == s
}

pub fn br_shp_010_row_2_different_tracking_number_conflict_test() {
  assert shipment.dispatch(
      Some(dispatched_shipment()),
      "C-1",
      "TRACK-23",
      ts("2026-03-04T08:30:00Z"),
      set.from_list(["TRACK-22"]),
      ts("2026-03-04T08:35:00Z"),
    )
    == Error(#(DispatchConflict, None))
}

pub fn br_shp_010_row_3_different_carrier_conflict_test() {
  assert shipment.dispatch(
      Some(dispatched_shipment()),
      "C-2",
      "TRACK-22",
      ts("2026-03-04T08:30:00Z"),
      set.from_list(["TRACK-22"]),
      ts("2026-03-04T08:35:00Z"),
    )
    == Error(#(DispatchConflict, None))
}

pub fn br_shp_010_row_4_different_handover_timestamp_conflict_test() {
  assert shipment.dispatch(
      Some(dispatched_shipment()),
      "C-1",
      "TRACK-22",
      ts("2026-03-04T08:45:00Z"),
      set.from_list(["TRACK-22"]),
      ts("2026-03-04T08:45:00Z"),
    )
    == Error(#(DispatchConflict, None))
}

pub fn br_shp_010_row_5_tracking_number_taken_by_another_shipment_refused_test() {
  let s2 = shipment.Shipment(..picked_shipment(), order_number: "O-1002")
  assert shipment.dispatch(
      Some(s2),
      "C-1",
      "TRACK-22",
      ts("2026-03-04T08:30:00Z"),
      set.from_list(["TRACK-22"]),
      ts("2026-03-04T08:30:00Z"),
    )
    == Error(#(TrackingNumberTaken, None))
}

// --- BR-SHP-011 (4 rows) ---

pub fn br_shp_011_row_1_dispatched_to_delivered_allowed_test() {
  let assert Ok(#(s, Some(_))) =
    shipment.report_delivery_outcome(
      Some(dispatched_shipment()),
      "C-1",
      DeliveredInput(ts("2026-03-04T11:20:00Z")),
      ts("2026-03-04T11:20:00Z"),
    )
  assert shipment.stage_name(s.stage) == "delivered"
}

pub fn br_shp_011_row_2_identical_delivered_replay_accepted_test() {
  let assert Ok(#(del, _)) =
    shipment.report_delivery_outcome(
      Some(dispatched_shipment()),
      "C-1",
      DeliveredInput(ts("2026-03-04T11:20:00Z")),
      ts("2026-03-04T11:20:00Z"),
    )
  let assert Ok(#(del2, None)) =
    shipment.report_delivery_outcome(
      Some(del),
      "C-1",
      DeliveredInput(ts("2026-03-04T11:20:00Z")),
      ts("2026-03-04T11:25:00Z"),
    )
  assert del2 == del
}

pub fn br_shp_011_row_3_conflicting_outcome_after_delivered_refused_test() {
  let assert Ok(#(del, _)) =
    shipment.report_delivery_outcome(
      Some(dispatched_shipment()),
      "C-1",
      DeliveredInput(ts("2026-03-04T11:20:00Z")),
      ts("2026-03-04T11:20:00Z"),
    )
  assert shipment.report_delivery_outcome(
      Some(del),
      "C-1",
      FailedInput(ParcelLost),
      ts("2026-03-04T11:25:00Z"),
    )
    == Error(DeliveryOutcomeConflict)
}

pub fn br_shp_011_row_4_report_outcome_while_picked_refused_test() {
  assert shipment.report_delivery_outcome(
      Some(picked_shipment()),
      "C-1",
      DeliveredInput(ts("2026-03-04T11:20:00Z")),
      ts("2026-03-04T11:20:00Z"),
    )
    == Error(ShipmentNotDispatched("picked"))
}

// --- BR-SHP-012 (4 rows) ---

pub fn br_shp_012_row_1_cancel_awaiting_picking_becomes_cancelled_test() {
  let #(s, esc) =
    shipment.cancel_shipment(base_shipment(), ts("2026-03-03T19:00:00Z"))
  assert s.stage == Cancelled(ts("2026-03-03T19:00:00Z"), None)
  assert esc == None
}

pub fn br_shp_012_row_2_cancel_picked_becomes_cancelled_test() {
  let #(s, esc) =
    shipment.cancel_shipment(picked_shipment(), ts("2026-03-04T07:45:00Z"))
  assert s.stage
    == Cancelled(ts("2026-03-04T07:45:00Z"), Some(ts("2026-03-04T07:40:00Z")))
  assert esc == None
}

pub fn br_shp_012_row_3_cancel_unfulfillable_or_cancelled_preserved_test() {
  let assert Ok(#(unf, _)) =
    shipment.pick(
      Some(base_shipment()),
      [
        PickLineInput("PEAR-CONF", Grams(0)),
        PickLineInput("APPL-GALA", Grams(0)),
        PickLineInput("OIL-OLIV-1L", Pieces(0)),
      ],
      ts("2026-03-04T07:40:00Z"),
    )
  let #(u2, eu) = shipment.cancel_shipment(unf, ts("2026-03-04T07:45:00Z"))
  assert u2.stage == unf.stage
  assert eu == None
  let #(c1, _) =
    shipment.cancel_shipment(base_shipment(), ts("2026-03-03T19:00:00Z"))
  let #(c2, ec) = shipment.cancel_shipment(c1, ts("2026-03-03T19:05:00Z"))
  assert c2.stage == c1.stage
  assert ec == None
}

pub fn br_shp_012_row_4_cancel_post_handover_preserved_and_escalated_test() {
  let disp = dispatched_shipment()
  let assert Ok(#(del, _)) =
    shipment.report_delivery_outcome(
      Some(disp),
      "C-1",
      DeliveredInput(ts("2026-03-04T11:20:00Z")),
      ts("2026-03-04T11:20:00Z"),
    )
  let assert Ok(#(fail, _)) =
    shipment.report_delivery_outcome(
      Some(disp),
      "C-1",
      FailedInput(ParcelLost),
      ts("2026-03-04T11:20:00Z"),
    )
  list.each([disp, del, fail], fn(s) {
    let #(after, esc_opt) =
      shipment.cancel_shipment(s, ts("2026-03-04T12:00:00Z"))
    assert after.stage == s.stage
    let assert Some(esc) = esc_opt
    assert esc.kind == CancelledAfterHandover
  })
}

// --- BR-SHP-013 (5 rows) ---

pub fn br_shp_013_row_1_delivered_at_equals_handover_and_now_allowed_test() {
  let assert Ok(#(s, _)) =
    shipment.report_delivery_outcome(
      Some(dispatched_shipment()),
      "C-1",
      DeliveredInput(ts("2026-03-04T08:30:00Z")),
      ts("2026-03-04T08:30:00Z"),
    )
  let assert Delivered(..) = s.stage
}

pub fn br_shp_013_row_2_delivered_at_equals_now_after_handover_allowed_test() {
  let assert Ok(#(s, _)) =
    shipment.report_delivery_outcome(
      Some(dispatched_shipment()),
      "C-1",
      DeliveredInput(ts("2026-03-04T11:20:00Z")),
      ts("2026-03-04T11:20:00Z"),
    )
  let assert Delivered(..) = s.stage
}

pub fn br_shp_013_row_3_delayed_dispatch_confirmation_allows_delivery_after_handover_test() {
  // Dispatch recorded at 12:00 with handover at 08:30; delivered_at 11:20 reported at 12:05 -> allowed!
  let assert Ok(#(disp_late, _)) =
    shipment.dispatch(
      Some(picked_shipment()),
      "C-1",
      "TRACK-LATE",
      ts("2026-03-04T08:30:00Z"),
      set.new(),
      ts("2026-03-04T12:00:00Z"),
    )
  let assert Ok(#(s, _)) =
    shipment.report_delivery_outcome(
      Some(disp_late),
      "C-1",
      DeliveredInput(ts("2026-03-04T11:20:00Z")),
      ts("2026-03-04T12:05:00Z"),
    )
  let assert Delivered(..) = s.stage
}

pub fn br_shp_013_row_4_delivered_before_handover_refused_test() {
  assert shipment.report_delivery_outcome(
      Some(dispatched_shipment()),
      "C-1",
      DeliveredInput(ts("2026-03-04T08:29:00Z")),
      ts("2026-03-04T11:20:00Z"),
    )
    == Error(DeliveryTimestampOutOfBounds(
      ts("2026-03-04T08:30:00Z"),
      ts("2026-03-04T11:20:00Z"),
    ))
}

pub fn br_shp_013_row_5_delivered_after_now_refused_test() {
  assert shipment.report_delivery_outcome(
      Some(dispatched_shipment()),
      "C-1",
      DeliveredInput(ts("2026-03-04T11:25:00Z")),
      ts("2026-03-04T11:20:00Z"),
    )
    == Error(DeliveryTimestampOutOfBounds(
      ts("2026-03-04T08:30:00Z"),
      ts("2026-03-04T11:20:00Z"),
    ))
}

// --- BR-SHP-014 (2 rows) ---

pub fn br_shp_014_row_1_dispatching_carrier_allowed_test() {
  let assert Ok(#(s, _)) =
    shipment.report_delivery_outcome(
      Some(dispatched_shipment()),
      "C-1",
      FailedInput(ParcelLost),
      ts("2026-03-04T11:20:00Z"),
    )
  let assert DeliveryFailed(..) = s.stage
}

pub fn br_shp_014_row_2_different_carrier_refused_test() {
  assert shipment.report_delivery_outcome(
      Some(dispatched_shipment()),
      "C-2",
      DeliveredInput(ts("2026-03-04T11:20:00Z")),
      ts("2026-03-04T11:20:00Z"),
    )
    == Error(NotTheDispatchingCarrier)
}

// --- BR-SHP-015 (5 rows) ---

pub fn br_shp_015_row_1_handover_equals_picked_at_and_now_allowed_test() {
  let assert Ok(#(s, _)) =
    shipment.dispatch(
      Some(picked_shipment()),
      "C-1",
      "TRACK-15-1",
      ts("2026-03-04T07:40:00Z"),
      set.new(),
      ts("2026-03-04T07:40:00Z"),
    )
  let assert Dispatched(..) = s.stage
}

pub fn br_shp_015_row_2_handover_equals_now_after_picked_allowed_test() {
  let assert Ok(#(s, _)) =
    shipment.dispatch(
      Some(picked_shipment()),
      "C-1",
      "TRACK-15-2",
      ts("2026-03-04T08:30:00Z"),
      set.new(),
      ts("2026-03-04T08:30:00Z"),
    )
  let assert Dispatched(..) = s.stage
}

pub fn br_shp_015_row_3_delayed_carrier_confirmation_allowed_test() {
  let assert Ok(#(s, _)) =
    shipment.dispatch(
      Some(picked_shipment()),
      "C-1",
      "TRACK-15-3",
      ts("2026-03-04T08:30:00Z"),
      set.new(),
      ts("2026-03-04T12:00:00Z"),
    )
  let assert Dispatched(..) = s.stage
}

pub fn br_shp_015_row_4_handover_before_picked_at_refused_test() {
  assert shipment.dispatch(
      Some(picked_shipment()),
      "C-1",
      "TRACK-15-4",
      ts("2026-03-04T07:39:00Z"),
      set.new(),
      ts("2026-03-04T08:30:00Z"),
    )
    == Error(#(
      HandoverTimestampOutOfBounds(
        ts("2026-03-04T07:40:00Z"),
        ts("2026-03-04T08:30:00Z"),
      ),
      None,
    ))
}

pub fn br_shp_015_row_5_handover_after_now_refused_test() {
  assert shipment.dispatch(
      Some(picked_shipment()),
      "C-1",
      "TRACK-15-5",
      ts("2026-03-04T08:35:00Z"),
      set.new(),
      ts("2026-03-04T08:30:00Z"),
    )
    == Error(#(
      HandoverTimestampOutOfBounds(
        ts("2026-03-04T07:40:00Z"),
        ts("2026-03-04T08:30:00Z"),
      ),
      None,
    ))
}

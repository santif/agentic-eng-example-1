import gleam/option.{None, Some}
import gleam/set
import shipping/domain/shipment.{
  CancelledAfterHandover, CollectedAfterCancellation, DeliveredInput,
  DeliveryAddress, DeliveryOutcomeConflict, DeliveryOutcomeUnknown,
  DeliveryTimestampMissing, DeliveryTimestampOutOfBounds, DispatchConflict,
  FailedInput, FailureReasonUnknown, Grams, HandoverTimestampOutOfBounds,
  LineNotCovered, LineNotOnShipment, LineRepeated, NotTheDispatchingCarrier,
  OrderCutOffNotReached, ParcelLost, PickLineInput, PickingConflict,
  PickingResultInvalid, PickingResultUnreadable, PieceCountOutOfBounds,
  PieceCountRequired, Pieces, ProductCodeBlank, ShipmentCancelled, ShipmentLine,
  ShipmentNotDispatched, ShipmentNotPicked, TrackingNumberMalformed,
  TrackingNumberTaken, Unfulfillable, Unit, Weighed, WeightOutOfBounds,
  WeightRequired,
}
import timekit/calendar
import timekit/timestamp

fn sample_shipment() -> shipment.Shipment {
  let assert Ok(d) = calendar.parse("2026-03-04")
  let assert Ok(co) = timestamp.parse("2026-03-03T20:00:00Z")
  shipment.create_shipment(
    "O-1001",
    d,
    co,
    DeliveryAddress("Ada", "12 High St", "London", "SW1A 1AA"),
    None,
    [
      ShipmentLine("PEAR-CONF", "Pears", Weighed, Grams(500), None),
      ShipmentLine("OIL-OLIV-1L", "Olive oil", Unit, Pieces(2), None),
    ],
  )
}

pub fn picking_validation_unfulfillable_and_conflict_test() {
  let s = sample_shipment()
  let assert Ok(before_co) = timestamp.parse("2026-03-03T19:59:59Z")
  let assert Ok(after_co) = timestamp.parse("2026-03-04T07:40:00Z")

  // Picking list excludes before cut-off, includes at/after cut-off, ordered by earliest delivery_date
  assert shipment.picking_list([s], before_co) == []
  assert shipment.picking_list([s], after_co) == [s]
  let assert Ok(d_mar6) = calendar.parse("2026-03-06")
  let assert Ok(d_mar5) = calendar.parse("2026-03-05")
  let assert Ok(d_mar3) = calendar.parse("2026-03-03")
  let assert Ok(co_mar5) = timestamp.parse("2026-03-05T20:00:00Z")
  let assert Ok(co_mar4) = timestamp.parse("2026-03-04T20:00:00Z")
  let assert Ok(co_mar2) = timestamp.parse("2026-03-02T20:00:00Z")
  let s_mar6 =
    shipment.create_shipment(
      "O-MAR6",
      d_mar6,
      co_mar5,
      s.delivery_address,
      None,
      s.lines,
    )
  let s_mar5 =
    shipment.create_shipment(
      "O-MAR5",
      d_mar5,
      co_mar4,
      s.delivery_address,
      None,
      s.lines,
    )
  let s_mar3 =
    shipment.create_shipment(
      "O-MAR3",
      d_mar3,
      co_mar2,
      s.delivery_address,
      None,
      s.lines,
    )
  let assert Ok(t_mar5_morning) = timestamp.parse("2026-03-05T07:00:00Z")
  // At 2026-03-05 07:00: O-MAR6 cut-off (2026-03-05 20:00) not reached yet; remaining sorted earliest date first!
  let ordered =
    shipment.picking_list([s_mar6, s_mar5, s, s_mar3], t_mar5_morning)
  assert [s_mar3.order_number, s.order_number, s_mar5.order_number]
    == [
      case ordered {
        [a, _, _] -> a.order_number
        _ -> ""
      },
      case ordered {
        [_, b, _] -> b.order_number
        _ -> ""
      },
      case ordered {
        [_, _, c] -> c.order_number
        _ -> ""
      },
    ]

  // Blank product_code -> 400 picking-result-unreadable
  assert shipment.pick(Some(s), [PickLineInput("   ", Grams(500))], after_co)
    == Error(PickingResultUnreadable([ProductCodeBlank(1)]))
  assert shipment.pick(
      Some(s),
      [PickLineInput("\u{00A0}", Grams(500))],
      after_co,
    )
    == Error(PickingResultUnreadable([ProductCodeBlank(1)]))

  // Before cut-off refused
  assert shipment.pick(
      Some(s),
      [
        PickLineInput("PEAR-CONF", Grams(500)),
        PickLineInput("OIL-OLIV-1L", Pieces(2)),
      ],
      before_co,
    )
    == Error(OrderCutOffNotReached(s.order_cut_off))

  // Accumulated violations: overweight, repeated, extra, wrong measure, missing
  assert shipment.pick(
      Some(s),
      [
        PickLineInput("PEAR-CONF", Grams(551)),
        PickLineInput("PEAR-CONF", Grams(500)),
        PickLineInput("EXTRA", Pieces(1)),
      ],
      after_co,
    )
    == Error(
      PickingResultInvalid([
        WeightOutOfBounds("PEAR-CONF", 550),
        LineRepeated("PEAR-CONF"),
        LineNotOnShipment("EXTRA"),
        LineNotCovered("OIL-OLIV-1L"),
      ]),
    )

  assert shipment.pick(
      Some(s),
      [
        PickLineInput("PEAR-CONF", Pieces(1)),
        PickLineInput("OIL-OLIV-1L", Grams(100)),
      ],
      after_co,
    )
    == Error(
      PickingResultInvalid([
        WeightRequired("PEAR-CONF", 550),
        PieceCountRequired("OIL-OLIV-1L", 2),
      ]),
    )

  assert shipment.pick(
      Some(s),
      [
        PickLineInput("PEAR-CONF", Grams(540)),
        PickLineInput("OIL-OLIV-1L", Pieces(3)),
      ],
      after_co,
    )
    == Error(PickingResultInvalid([PieceCountOutOfBounds("OIL-OLIV-1L", 2)]))

  // All-zero picking -> Unfulfillable
  let assert Ok(#(unfulf, _)) =
    shipment.pick(
      Some(s),
      [
        PickLineInput("PEAR-CONF", Grams(0)),
        PickLineInput("OIL-OLIV-1L", Pieces(0)),
      ],
      after_co,
    )
  assert unfulf.stage == Unfulfillable(after_co)

  // Normal pick + idempotent replay + conflict
  let good_lines = [
    PickLineInput("PEAR-CONF", Grams(540)),
    PickLineInput("OIL-OLIV-1L", Pieces(2)),
  ]
  let assert Ok(#(picked, Some(_))) =
    shipment.pick(Some(s), good_lines, after_co)
  let assert Ok(#(_, None)) = shipment.pick(Some(picked), good_lines, after_co)
  assert shipment.pick(
      Some(picked),
      [
        PickLineInput("PEAR-CONF", Grams(500)),
        PickLineInput("OIL-OLIV-1L", Pieces(2)),
      ],
      after_co,
    )
    == Error(PickingConflict)
}

pub fn dispatch_delivery_and_cancellation_escalation_test() {
  let s = sample_shipment()
  let assert Ok(t_pick) = timestamp.parse("2026-03-04T07:40:00Z")
  let assert Ok(t_handover) = timestamp.parse("2026-03-04T08:30:00Z")
  let assert Ok(t_deliver) = timestamp.parse("2026-03-04T11:20:00Z")

  // Tracking number form (BR-SHP-009)
  assert !shipment.is_valid_tracking_number("")
  assert !shipment.is_valid_tracking_number(" TRACK-1")
  assert !shipment.is_valid_tracking_number("TRACK-1 ")
  assert shipment.is_valid_tracking_number("TRACK-22")

  assert shipment.dispatch(
      Some(s),
      "C-1",
      " BAD ",
      t_handover,
      set.new(),
      t_handover,
    )
    == Error(#(TrackingNumberMalformed, None))
  assert shipment.dispatch(
      Some(s),
      "C-1",
      "TRACK-22",
      t_handover,
      set.new(),
      t_handover,
    )
    == Error(#(ShipmentNotPicked("awaiting-picking"), None))

  let assert Ok(#(picked, _)) =
    shipment.pick(
      Some(s),
      [
        PickLineInput("PEAR-CONF", Grams(540)),
        PickLineInput("OIL-OLIV-1L", Pieces(2)),
      ],
      t_pick,
    )

  // Handover before picking refused (BR-SHP-015)
  let assert Ok(t_early) = timestamp.parse("2026-03-04T07:39:59Z")
  assert shipment.dispatch(
      Some(picked),
      "C-1",
      "TRACK-22",
      t_early,
      set.new(),
      t_handover,
    )
    == Error(#(HandoverTimestampOutOfBounds(t_pick, t_handover), None))

  // Tracking number taken (BR-SHP-010)
  assert shipment.dispatch(
      Some(picked),
      "C-1",
      "TRACK-22",
      t_handover,
      set.from_list(["TRACK-22"]),
      t_handover,
    )
    == Error(#(TrackingNumberTaken, None))

  // Cancelled from picked + delayed dispatch -> ShipmentCancelled + CollectedAfterCancellation escalation!
  let assert #(cancelled_picked, None) =
    shipment.cancel_shipment(picked, t_handover)
  let assert Error(#(ShipmentCancelled, Some(esc))) =
    shipment.dispatch(
      Some(cancelled_picked),
      "C-1",
      "TRACK-22",
      t_handover,
      set.new(),
      t_handover,
    )
  assert esc.kind == CollectedAfterCancellation

  // Successful dispatch + idempotent replay + conflict + post-handover cancel escalation
  let assert Ok(#(dispatched, Some(_))) =
    shipment.dispatch(
      Some(picked),
      "C-1",
      "TRACK-22",
      t_handover,
      set.new(),
      t_handover,
    )
  let assert Ok(#(_, None)) =
    shipment.dispatch(
      Some(dispatched),
      "C-1",
      "TRACK-22",
      t_handover,
      set.from_list(["TRACK-22"]),
      t_handover,
    )
  assert shipment.dispatch(
      Some(dispatched),
      "C-1",
      "TRACK-99",
      t_handover,
      set.new(),
      t_handover,
    )
    == Error(#(DispatchConflict, None))
  let assert #(_, Some(post_esc)) =
    shipment.cancel_shipment(dispatched, t_deliver)
  assert post_esc.kind == CancelledAfterHandover

  // Delivery outcome parsing (including delivery-timestamp-missing!)
  assert shipment.parse_delivery_outcome("bogus", None, None)
    == Error(DeliveryOutcomeUnknown)
  assert shipment.parse_delivery_outcome("delivered", None, None)
    == Error(DeliveryTimestampMissing)
  assert shipment.parse_delivery_outcome("failed", None, None)
    == Error(FailureReasonUnknown)
  assert shipment.parse_delivery_outcome("failed", None, Some("bad"))
    == Error(FailureReasonUnknown)

  // Delivery outcome rules (BR-SHP-011, BR-SHP-013, BR-SHP-014)
  assert shipment.report_delivery_outcome(
      Some(picked),
      "C-1",
      DeliveredInput(t_deliver),
      t_deliver,
    )
    == Error(ShipmentNotDispatched("picked"))
  assert shipment.report_delivery_outcome(
      Some(dispatched),
      "C-OTHER",
      DeliveredInput(t_deliver),
      t_deliver,
    )
    == Error(NotTheDispatchingCarrier)
  assert shipment.report_delivery_outcome(
      Some(dispatched),
      "C-1",
      DeliveredInput(t_pick),
      t_deliver,
    )
    == Error(DeliveryTimestampOutOfBounds(t_handover, t_deliver))

  let assert Ok(#(delivered, Some(_))) =
    shipment.report_delivery_outcome(
      Some(dispatched),
      "C-1",
      DeliveredInput(t_deliver),
      t_deliver,
    )
  let assert Ok(#(_, None)) =
    shipment.report_delivery_outcome(
      Some(delivered),
      "C-1",
      DeliveredInput(t_deliver),
      t_deliver,
    )
  assert shipment.report_delivery_outcome(
      Some(delivered),
      "C-1",
      FailedInput(ParcelLost),
      t_deliver,
    )
    == Error(DeliveryOutcomeConflict)
}

pub fn shipment_preserves_optional_delivery_note_in_picking_list_test() {
  let assert Ok(d) = calendar.parse("2026-03-04")
  let assert Ok(co) = timestamp.parse("2026-03-03T20:00:00Z")
  let assert Ok(after_co) = timestamp.parse("2026-03-04T07:40:00Z")
  let lines = [ShipmentLine("OIL-OLIV-1L", "Olive oil", Unit, Pieces(2), None)]
  let addr = DeliveryAddress("Ada", "12 High St", "London", "SW1A 1AA")

  let with_note =
    shipment.create_shipment(
      "O-2001",
      d,
      co,
      addr,
      Some("Leave by the back gate"),
      lines,
    )
  let without_note =
    shipment.create_shipment("O-2002", d, co, addr, None, lines)

  assert with_note.delivery_note == Some("Leave by the back gate")
  assert without_note.delivery_note == None

  let eligible = shipment.picking_list([without_note, with_note], after_co)
  assert eligible == [with_note, without_note]
}

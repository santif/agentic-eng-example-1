import gleam/dict
import gleam/option.{None, Some}
import ordering/domain/catalogue.{
  OfferStatusUnknown, ProductCodeBlank, ProductCodeTaken, ProductNameBlank,
  ProductNotFound, ProductPriceBelowOneCent, SellingMethodUnknown,
}
import ordering/domain/order.{
  AddressFieldBlank, BelowMinimumOrderValue, CancelCutOffReached,
  CancelOrderNotFound, LineAlreadyRefunded, MeasureMismatch, NoOrderLine,
  NothingCharged, OrderCutOffReached, OrderLineInput, OrderNotDelivered,
  OrderRequestInvalid, OrderStageTooLate, OutsideRefundWindow,
  PieceCountOutOfBounds, ProductNotOnOffer, ProductNotOnOrder, ProductRepeated,
  RefundReasonUnknown, WeightOutOfBounds,
}
import ordering/domain/types.{
  type DeliveryAddress, type Product, DeliveryAddress, OnOffer, ParcelLost,
  PickedGrams, PickedPieces, Product, RecipientAbsent, RequestedGrams,
  RequestedPieces, Unit, Weighed, Withdrawn,
}
import timekit/calendar
import timekit/timestamp

fn sample_catalogue() -> dict.Dict(String, Product) {
  dict.from_list([
    #(
      "PEAR-CONF",
      Product("PEAR-CONF", "Conference pears", Weighed, 201, OnOffer),
    ),
    #("APPL-GALA", Product("APPL-GALA", "Gala apples", Weighed, 201, OnOffer)),
    #(
      "OIL-OLIV-1L",
      Product("OIL-OLIV-1L", "Olive oil, 1 litre", Unit, 890, OnOffer),
    ),
    #("OLD-PROD", Product("OLD-PROD", "Old item", Unit, 500, Withdrawn)),
  ])
}

fn sample_address() -> DeliveryAddress {
  DeliveryAddress("Ada Lovelace", "12 High St", "London", "SW1A 1AA")
}

pub fn catalogue_rules_test() {
  assert catalogue.add_product(None, "   ", "Pears", "weighed", 200)
    == Error(ProductCodeBlank)
  assert catalogue.add_product(None, "P-1", "   ", "weighed", 200)
    == Error(ProductNameBlank)
  assert catalogue.add_product(None, "P-1", "Pears", "litres", 200)
    == Error(SellingMethodUnknown)
  assert catalogue.add_product(None, "P-1", "Pears", "weighed", 0)
    == Error(ProductPriceBelowOneCent)

  let assert Ok(prod) =
    catalogue.add_product(None, "P-1", "Pears", "weighed", 201)
  assert catalogue.add_product(Some(prod), "P-1", "Other", "unit", 500)
    == Error(ProductCodeTaken)
  assert catalogue.set_price(None, 300) == Error(ProductNotFound)
  assert catalogue.set_price(Some(prod), 0) == Error(ProductPriceBelowOneCent)
  let assert Ok(repriced) = catalogue.set_price(Some(prod), 249)
  assert repriced.price_cents == 249
  assert repriced.selling_method == Weighed

  assert catalogue.change_offer_status(Some(repriced), "paused")
    == Error(OfferStatusUnknown)
  let assert Ok(withdrawn) =
    catalogue.change_offer_status(Some(repriced), "withdrawn")
  assert withdrawn.offer_status == Withdrawn
}

pub fn order_placement_accumulates_all_violations_and_checks_minimum_test() {
  let assert Ok(delivery) = calendar.parse("2026-03-04")
  let assert Ok(after_cutoff) = timestamp.parse("2026-03-03T20:00:00Z")
  let bad_addr = DeliveryAddress("", "12 High St", "   ", "SW1A 1AA")

  let res =
    order.place(
      "O-1001",
      "CUST-1",
      "ada@example.com",
      delivery,
      bad_addr,
      None,
      [],
      sample_catalogue(),
      after_cutoff,
    )
  assert res
    == Error(
      OrderRequestInvalid([
        OrderCutOffReached(after_cutoff),
        AddressFieldBlank("recipient_name"),
        AddressFieldBlank("city"),
        NoOrderLine,
      ]),
    )

  let assert Ok(before_cutoff) = timestamp.parse("2026-03-02T10:15:00Z")
  let line_res =
    order.place(
      "O-1001",
      "CUST-1",
      "ada@example.com",
      delivery,
      sample_address(),
      None,
      [
        OrderLineInput("PEAR-CONF", RequestedGrams(520)),
        OrderLineInput("PEAR-CONF", RequestedGrams(500)),
        OrderLineInput("OLD-PROD", RequestedPieces(1)),
        OrderLineInput("OIL-OLIV-1L", RequestedGrams(500)),
        OrderLineInput("OIL-OLIV-1L", RequestedPieces(51)),
      ],
      sample_catalogue(),
      before_cutoff,
    )
  assert line_res
    == Error(
      OrderRequestInvalid([
        WeightOutOfBounds("PEAR-CONF"),
        ProductRepeated("PEAR-CONF"),
        ProductNotOnOffer("OLD-PROD"),
        MeasureMismatch("OIL-OLIV-1L", Unit),
        ProductRepeated("OIL-OLIV-1L"),
      ]),
    )

  // Piece count out of bounds alone
  assert order.place(
      "O-1001",
      "CUST-1",
      "ada@example.com",
      delivery,
      sample_address(),
      None,
      [OrderLineInput("OIL-OLIV-1L", RequestedPieces(51))],
      sample_catalogue(),
      before_cutoff,
    )
    == Error(OrderRequestInvalid([PieceCountOutOfBounds("OIL-OLIV-1L")]))

  // Blank / whitespace postcode refused (BR-ORD-022)
  assert order.place(
      "O-1001",
      "CUST-1",
      "ada@example.com",
      delivery,
      DeliveryAddress("Ada Lovelace", "12 High St", "London", ""),
      None,
      [OrderLineInput("OIL-OLIV-1L", RequestedPieces(2))],
      sample_catalogue(),
      before_cutoff,
    )
    == Error(OrderRequestInvalid([AddressFieldBlank("postcode")]))
  assert order.place(
      "O-1001",
      "CUST-1",
      "ada@example.com",
      delivery,
      DeliveryAddress("Ada Lovelace", "12 High St", "London", "   "),
      None,
      [OrderLineInput("OIL-OLIV-1L", RequestedPieces(2))],
      sample_catalogue(),
      before_cutoff,
    )
    == Error(OrderRequestInvalid([AddressFieldBlank("postcode")]))

  // Below minimum order value (101 < 1500)
  assert order.place(
      "O-1001",
      "CUST-1",
      "ada@example.com",
      delivery,
      sample_address(),
      None,
      [OrderLineInput("PEAR-CONF", RequestedGrams(500))],
      sample_catalogue(),
      before_cutoff,
    )
    == Error(BelowMinimumOrderValue(101, 1500))
}

pub fn order_lifecycle_cancellation_and_refund_rules_test() {
  let assert Ok(delivery) = calendar.parse("2026-03-04")
  let assert Ok(t_place) = timestamp.parse("2026-03-02T10:15:00Z")
  let assert Ok(t_confirm) = timestamp.parse("2026-03-02T10:17:01Z")
  let assert Ok(t_cutoff) = timestamp.parse("2026-03-03T20:00:00Z")
  let assert Ok(t_pick) = timestamp.parse("2026-03-04T07:40:00Z")
  let assert Ok(t_dispatch) = timestamp.parse("2026-03-04T08:30:00Z")
  let assert Ok(t_deliver) = timestamp.parse("2026-03-04T11:20:00Z")
  let assert Ok(t_refund) = timestamp.parse("2026-03-05T09:00:00Z")
  let assert Ok(t_late_refund) = timestamp.parse("2026-03-06T11:20:01Z")

  let assert Ok(#(placed, _)) =
    order.place(
      "O-1001",
      "CUST-1",
      "ada@example.com",
      delivery,
      sample_address(),
      None,
      [
        OrderLineInput("PEAR-CONF", RequestedGrams(500)),
        OrderLineInput("APPL-GALA", RequestedGrams(500)),
        OrderLineInput("OIL-OLIV-1L", RequestedPieces(2)),
      ],
      sample_catalogue(),
      t_place,
    )
  assert placed.estimated_total_cents == 2471
  assert placed.maximum_total_cents == 2491

  // Own orders only (BR-GEN-002)
  assert order.cancel(Some(placed), "OTHER", t_place)
    == Error(CancelOrderNotFound)

  // Awaiting payment at/after cut-off refused with order-cut-off-reached (UC-003 / BR-ORD-018)
  assert order.cancel(Some(placed), "CUST-1", t_cutoff)
    == Error(CancelCutOffReached(t_cutoff))
  assert order.cancel(
      Some(placed),
      "CUST-1",
      timestamp.add_seconds(t_cutoff, 60),
    )
    == Error(CancelCutOffReached(t_cutoff))

  // Confirmed -> at cut-off refused with order-cut-off-reached
  let #(confirmed, _) = order.confirm(placed, 2491, t_confirm)
  assert order.cancel(Some(confirmed), "CUST-1", t_cutoff)
    == Error(CancelCutOffReached(t_cutoff))

  // Finalized -> stage checked BEFORE cut-off -> OrderStageTooLate
  let picked =
    dict.from_list([
      #("PEAR-CONF", PickedGrams(540)),
      #("APPL-GALA", PickedGrams(0)),
      #("OIL-OLIV-1L", PickedPieces(2)),
    ])
  let #(finalized, _) = order.finalize_total(confirmed, picked, t_pick)
  assert order.cancel(Some(finalized), "CUST-1", t_pick)
    == Error(OrderStageTooLate("finalized"))

  // Line refund before delivery
  assert order.request_line_refund(
      Some(finalized),
      "CUST-1",
      "PEAR-CONF",
      "poor-quality",
      "REF-1",
      t_pick,
    )
    == Error(OrderNotDelivered("finalized"))

  // Dispatch & failed delivery (parcel lost grants refund; recipient absent grants none)
  let dispatched =
    order.record_dispatch(finalized, "C-1", "TRACK-22", t_dispatch, t_dispatch)
  let #(_, lost_events) =
    order.record_delivery_failure(
      dispatched,
      ParcelLost,
      fn() { "REF-9" },
      t_deliver,
    )
  assert lost_events |> list_len == 2
  let #(_, absent_events) =
    order.record_delivery_failure(
      dispatched,
      RecipientAbsent,
      fn() { "REF-10" },
      t_deliver,
    )
  assert absent_events |> list_len == 1

  // Delivery & line refund rules (BR-ORD-021)
  let delivered = order.record_delivery(dispatched, t_deliver, t_deliver)
  assert order.request_line_refund(
      Some(delivered),
      "CUST-1",
      "PEAR-CONF",
      "bogus-reason",
      "REF-1",
      t_refund,
    )
    == Error(RefundReasonUnknown)
  assert order.request_line_refund(
      Some(delivered),
      "CUST-1",
      "PEAR-CONF",
      "poor-quality",
      "REF-1",
      t_late_refund,
    )
    == Error(OutsideRefundWindow(t_deliver, timestamp.add_hours(t_deliver, 48)))
  assert order.request_line_refund(
      Some(delivered),
      "CUST-1",
      "UNKNOWN",
      "poor-quality",
      "REF-1",
      t_refund,
    )
    == Error(ProductNotOnOrder)
  assert order.request_line_refund(
      Some(delivered),
      "CUST-1",
      "APPL-GALA",
      "poor-quality",
      "REF-1",
      t_refund,
    )
    == Error(NothingCharged)

  let assert Ok(#(refunded_order, refund, _)) =
    order.request_line_refund(
      Some(delivered),
      "CUST-1",
      "PEAR-CONF",
      "poor-quality",
      "REF-1",
      t_refund,
    )
  assert refund.amount_cents == 109
  assert order.request_line_refund(
      Some(refunded_order),
      "CUST-1",
      "PEAR-CONF",
      "damaged",
      "REF-2",
      t_refund,
    )
    == Error(LineAlreadyRefunded)
}

fn list_len(xs: List(a)) -> Int {
  case xs {
    [] -> 0
    [_, ..t] -> 1 + list_len(t)
  }
}

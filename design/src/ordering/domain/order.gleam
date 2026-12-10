//// Ordering order aggregate, stage-typed state machine, and pure decision functions.
//// @implements BR-ORD-002, BR-ORD-003, BR-ORD-004, BR-ORD-008, BR-ORD-013, BR-ORD-017, BR-ORD-018, BR-ORD-019, BR-ORD-020, BR-ORD-021, BR-ORD-027, BR-GEN-002, UC-001, UC-003, UC-009, UC-010, ORD-R001, ORD-R002, ORD-R003, ORD-R004, ORD-R005, ORD-R006, ORD-R007, ORD-R008, ORD-R009

import gleam/dict.{type Dict}
import gleam/int
import gleam/list
import gleam/option.{type Option, None, Some}
import gleam/set
import gleam/string
import ordering/domain/pricing
import ordering/domain/types.{
  type CancellationReason, type DeliveryAddress, type FailureReason,
  type HistoryEntry, type PaymentFacts, type PickedQuantity, type Product,
  type RefundRecord, type RequestedQuantity, type SellingMethod, CustomerRequest,
  DeliveryRefund, HistoryEntry, LineRefund, OnOffer, ParcelDamaged, ParcelLost,
  PaymentAuthorized, PaymentCaptured, PaymentClosedAtZero, PaymentFacts,
  PaymentLapsed, PaymentOpen, PaymentVoided, PickedGrams, PickedPieces,
  RecipientAbsent, RefundGranted, RefundPaid, RefundRecord, RequestedGrams,
  RequestedPieces, ShipmentUnfulfillable, Unit, Weighed,
}
import timekit/calendar.{type Date}
import timekit/timestamp.{type Timestamp}

pub type OrderLineInput {
  OrderLineInput(product_code: String, requested_quantity: RequestedQuantity)
}

pub type OrderLine {
  OrderLine(
    product_code: String,
    product_name: String,
    selling_method: SellingMethod,
    requested_quantity: RequestedQuantity,
    agreed_price_cents: Int,
    estimated_amount_cents: Int,
    picked_quantity: Option(PickedQuantity),
    final_amount_cents: Option(Int),
  )
}

pub type OrderStage {
  AwaitingPayment
  Confirmed(confirmed_at: Timestamp)
  Finalized(
    confirmed_at: Timestamp,
    final_merchandise_total_cents: Int,
    final_total_cents: Int,
  )
  Dispatched(
    confirmed_at: Timestamp,
    final_merchandise_total_cents: Int,
    final_total_cents: Int,
    carrier_id: String,
    tracking_number: String,
    handed_over_at: Timestamp,
  )
  Delivered(
    confirmed_at: Timestamp,
    final_merchandise_total_cents: Int,
    final_total_cents: Int,
    carrier_id: String,
    tracking_number: String,
    handed_over_at: Timestamp,
    delivered_at: Timestamp,
  )
  Undelivered(
    confirmed_at: Timestamp,
    final_merchandise_total_cents: Int,
    final_total_cents: Int,
    carrier_id: String,
    tracking_number: String,
    handed_over_at: Timestamp,
    failure_reason: FailureReason,
  )
  Cancelled(reason: CancellationReason, cancelled_at: Timestamp)
}

pub type Order {
  Order(
    order_number: String,
    customer_id: String,
    customer_email: String,
    placed_at: Timestamp,
    delivery_date: Date,
    delivery_address: DeliveryAddress,
    delivery_note: Option(String),
    order_cut_off: Timestamp,
    lines: List(OrderLine),
    delivery_fee_cents: Int,
    estimated_merchandise_total_cents: Int,
    estimated_total_cents: Int,
    maximum_merchandise_total_cents: Int,
    maximum_total_cents: Int,
    stage: OrderStage,
    payment: PaymentFacts,
    refunds: List(RefundRecord),
    history: List(HistoryEntry),
  )
}

pub type PlacementViolation {
  NoOrderLine
  ProductRepeated(product_code: String)
  ProductNotOnOffer(product_code: String)
  WeightOutOfBounds(product_code: String)
  PieceCountOutOfBounds(product_code: String)
  MeasureMismatch(product_code: String, selling_method: SellingMethod)
  AddressFieldBlank(field: String)
  DeliveryNoteInvalid
  OrderCutOffReached(order_cut_off: Timestamp)
}

pub type PlacementRefusal {
  OrderRequestInvalid(violations: List(PlacementViolation))
  BelowMinimumOrderValue(
    estimated_merchandise_total_cents: Int,
    minimum_cents: Int,
  )
}

pub type CancelRefusal {
  CancelOrderNotFound
  OrderStageTooLate(stage: String)
  CancelCutOffReached(order_cut_off: Timestamp)
}

pub type LineRefundRefusal {
  RefundReasonUnknown
  RefundOrderNotFound
  OrderNotDelivered(stage: String)
  OutsideRefundWindow(from: Timestamp, to: Timestamp)
  ProductNotOnOrder
  NothingCharged
  LineAlreadyRefunded
}

pub type OrderingEvent {
  OrderPlacedEvent(order: Order)
  OrderConfirmedEvent(order: Order)
  OrderCancelledEvent(
    order_number: String,
    reason: CancellationReason,
    occurred_at: Timestamp,
  )
  OrderTotalFinalizedEvent(order: Order, occurred_at: Timestamp)
  OrderUndeliveredEvent(
    order_number: String,
    failure_reason: FailureReason,
    delivery_refund: Option(#(String, Int)),
    occurred_at: Timestamp,
  )
  RefundGrantedEvent(
    order_number: String,
    refund: RefundRecord,
    occurred_at: Timestamp,
  )
}

pub fn stage_name(stage: OrderStage) -> String {
  case stage {
    AwaitingPayment -> "awaiting-payment"
    Confirmed(..) -> "confirmed"
    Finalized(..) -> "finalized"
    Dispatched(..) -> "dispatched"
    Delivered(..) -> "delivered"
    Undelivered(..) -> "undelivered"
    Cancelled(..) -> "cancelled"
  }
}

pub fn can_be_cancelled(order: Order, now: Timestamp) -> Bool {
  case order.stage {
    AwaitingPayment | Confirmed(..) ->
      timestamp.is_before(now, order.order_cut_off)
    _ -> False
  }
}

pub fn refunded_cents(order: Order) -> Int {
  list.fold(order.refunds, 0, fn(acc, r) {
    case r.stage {
      RefundPaid(..) -> acc + r.amount_cents
      RefundGranted -> acc
    }
  })
}

/// Validates optional delivery note form (BR-ORD-027):
/// 1..=200 Unicode code points (scalar values), neither beginning nor ending with U+0020,
/// and containing no Unicode control characters (U+0000..=U+001F, U+007F, U+0080..=U+009F).
/// Does NOT use trim(), so non-U+0020 non-control characters like U+00A0 stay allowed identically across layers.
pub fn is_valid_delivery_note(value: String) -> Bool {
  let cps = string.to_utf_codepoints(value)
  let len = list.length(cps)
  case len >= 1 && len <= 200 {
    False -> False
    True -> {
      let first_ok = case list.first(cps) {
        Ok(cp) -> string.utf_codepoint_to_int(cp) != 32
        Error(Nil) -> False
      }
      let last_ok = case list.last(cps) {
        Ok(cp) -> string.utf_codepoint_to_int(cp) != 32
        Error(Nil) -> False
      }
      first_ok
      && last_ok
      && list.all(cps, fn(cp) {
        let n = string.utf_codepoint_to_int(cp)
        n >= 32 && n != 127 && !{ n >= 128 && n <= 159 }
      })
    }
  }
}

/// UC-001 Place an order: accumulates all validation violations first, then enforces BR-ORD-013 minimum value.
pub fn place(
  order_number: String,
  customer_id: String,
  customer_email: String,
  delivery_date: Date,
  delivery_address: DeliveryAddress,
  delivery_note: Option(String),
  line_inputs: List(OrderLineInput),
  catalogue: Dict(String, Product),
  now: Timestamp,
) -> Result(#(Order, OrderingEvent), PlacementRefusal) {
  let cut_off = pricing.order_cut_off(delivery_date)

  let cut_off_violations = case timestamp.is_before(now, cut_off) {
    True -> []
    False -> [OrderCutOffReached(cut_off)]
  }

  let address_violations =
    types.blank_address_fields(delivery_address)
    |> list.map(AddressFieldBlank)

  let delivery_note_violations = case delivery_note {
    None -> []
    Some(note) ->
      case is_valid_delivery_note(note) {
        True -> []
        False -> [DeliveryNoteInvalid]
      }
  }

  let #(line_violations, resolved_lines) =
    validate_lines(line_inputs, catalogue)

  let all_violations =
    list.flatten([
      cut_off_violations,
      address_violations,
      delivery_note_violations,
      line_violations,
    ])

  case all_violations {
    [_, ..] -> Error(OrderRequestInvalid(all_violations))
    [] -> {
      let exact_est =
        list.map(resolved_lines, fn(pair) {
          let #(prod, qty) = pair
          pricing.exact_requested_millicents(prod.price_cents, qty)
        })
      let #(est_merch_total, est_line_amounts) =
        pricing.allocate_line_amounts(exact_est)

      case est_merch_total < pricing.minimum_order_value_cents {
        True ->
          Error(BelowMinimumOrderValue(
            estimated_merchandise_total_cents: est_merch_total,
            minimum_cents: pricing.minimum_order_value_cents,
          ))
        False -> {
          let fee = pricing.delivery_fee_cents(est_merch_total)
          let est_total = est_merch_total + fee
          let exact_max_sum =
            list.fold(resolved_lines, 0, fn(acc, pair) {
              let #(prod, qty) = pair
              acc + pricing.exact_maximum_millicents(prod.price_cents, qty)
            })
          let max_merch_total = pricing.round_half_up_cents(exact_max_sum)
          let max_total = max_merch_total + fee

          let order_lines =
            list.map2(resolved_lines, est_line_amounts, fn(pair, est_amt) {
              let #(prod, qty) = pair
              OrderLine(
                product_code: prod.code,
                product_name: prod.name,
                selling_method: prod.selling_method,
                requested_quantity: qty,
                agreed_price_cents: prod.price_cents,
                estimated_amount_cents: est_amt,
                picked_quantity: None,
                final_amount_cents: None,
              )
            })

          let order =
            Order(
              order_number:,
              customer_id:,
              customer_email:,
              placed_at: now,
              delivery_date:,
              delivery_address:,
              delivery_note:,
              order_cut_off: cut_off,
              lines: order_lines,
              delivery_fee_cents: fee,
              estimated_merchandise_total_cents: est_merch_total,
              estimated_total_cents: est_total,
              maximum_merchandise_total_cents: max_merch_total,
              maximum_total_cents: max_total,
              stage: AwaitingPayment,
              payment: PaymentFacts(
                status: PaymentOpen,
                latest_decline_reason: None,
                authorized_cents: None,
                captured_cents: None,
                released_cents: None,
              ),
              refunds: [],
              history: [HistoryEntry(event: "Order Placed", occurred_at: now)],
            )
          Ok(#(order, OrderPlacedEvent(order)))
        }
      }
    }
  }
}

fn validate_lines(
  inputs: List(OrderLineInput),
  catalogue: Dict(String, Product),
) -> #(List(PlacementViolation), List(#(Product, RequestedQuantity))) {
  case inputs {
    [] -> #([NoOrderLine], [])
    _ -> {
      let #(_, violations_rev, resolved_rev) =
        list.fold(inputs, #(set.new(), [], []), fn(acc, line) {
          let #(seen, errs, ok_lines) = acc
          case set.contains(seen, line.product_code) {
            True -> #(
              seen,
              [ProductRepeated(line.product_code), ..errs],
              ok_lines,
            )
            False -> {
              let next_seen = set.insert(seen, line.product_code)
              case dict.get(catalogue, line.product_code) {
                Error(Nil) -> #(
                  next_seen,
                  [ProductNotOnOffer(line.product_code), ..errs],
                  ok_lines,
                )
                Ok(prod) ->
                  case prod.offer_status {
                    types.Withdrawn -> #(
                      next_seen,
                      [ProductNotOnOffer(line.product_code), ..errs],
                      ok_lines,
                    )
                    OnOffer ->
                      case prod.selling_method, line.requested_quantity {
                        Weighed, RequestedGrams(g) ->
                          case types.is_valid_requested_weight(g) {
                            True -> #(next_seen, errs, [
                              #(prod, line.requested_quantity),
                              ..ok_lines
                            ])
                            False -> #(
                              next_seen,
                              [WeightOutOfBounds(line.product_code), ..errs],
                              ok_lines,
                            )
                          }
                        Unit, RequestedPieces(p) ->
                          case types.is_valid_requested_pieces(p) {
                            True -> #(next_seen, errs, [
                              #(prod, line.requested_quantity),
                              ..ok_lines
                            ])
                            False -> #(
                              next_seen,
                              [PieceCountOutOfBounds(line.product_code), ..errs],
                              ok_lines,
                            )
                          }
                        method, _ -> #(
                          next_seen,
                          [MeasureMismatch(line.product_code, method), ..errs],
                          ok_lines,
                        )
                      }
                  }
              }
            }
          }
        })
      #(list.reverse(violations_rev), list.reverse(resolved_rev))
    }
  }
}

/// UC-003 Cancel an order (stage checked before cut-off so order-stage-too-late is reachable).
pub fn cancel(
  order_opt: Option(Order),
  customer_id: String,
  now: Timestamp,
) -> Result(#(Order, CancellationReason, Option(OrderingEvent)), CancelRefusal) {
  case order_opt {
    None -> Error(CancelOrderNotFound)
    Some(order) ->
      case order.customer_id == customer_id {
        False -> Error(CancelOrderNotFound)
        True ->
          case order.stage {
            Cancelled(reason:, ..) -> Ok(#(order, reason, None))
            Finalized(..) | Dispatched(..) | Delivered(..) | Undelivered(..) ->
              Error(OrderStageTooLate(stage_name(order.stage)))
            AwaitingPayment ->
              case timestamp.is_before(now, order.order_cut_off) {
                False -> Error(CancelCutOffReached(order.order_cut_off))
                True -> {
                  let next_payment =
                    PaymentFacts(..order.payment, status: PaymentClosedAtZero)
                  let updated =
                    Order(
                      ..order,
                      stage: Cancelled(
                        reason: CustomerRequest,
                        cancelled_at: now,
                      ),
                      payment: next_payment,
                      history: append_history(
                        order.history,
                        "Order Cancelled",
                        now,
                      ),
                    )
                  Ok(#(
                    updated,
                    CustomerRequest,
                    Some(OrderCancelledEvent(
                      order.order_number,
                      CustomerRequest,
                      now,
                    )),
                  ))
                }
              }
            Confirmed(..) ->
              case timestamp.is_before(now, order.order_cut_off) {
                False -> Error(CancelCutOffReached(order.order_cut_off))
                True -> {
                  let updated =
                    Order(
                      ..order,
                      stage: Cancelled(
                        reason: CustomerRequest,
                        cancelled_at: now,
                      ),
                      history: append_history(
                        order.history,
                        "Order Cancelled",
                        now,
                      ),
                    )
                  Ok(#(
                    updated,
                    CustomerRequest,
                    Some(OrderCancelledEvent(
                      order.order_number,
                      CustomerRequest,
                      now,
                    )),
                  ))
                }
              }
          }
      }
  }
}

/// UC-009 Request a line refund (BR-ORD-021).
pub fn request_line_refund(
  order_opt: Option(Order),
  customer_id: String,
  product_code: String,
  reason_raw: String,
  refund_reference: String,
  now: Timestamp,
) -> Result(#(Order, RefundRecord, OrderingEvent), LineRefundRefusal) {
  case types.parse_refund_reason(reason_raw) {
    Error(Nil) -> Error(RefundReasonUnknown)
    Ok(reason) ->
      case order_opt {
        None -> Error(RefundOrderNotFound)
        Some(order) ->
          case order.customer_id == customer_id {
            False -> Error(RefundOrderNotFound)
            True ->
              case order.stage {
                Delivered(delivered_at:, ..) -> {
                  let window_end = timestamp.add_hours(delivered_at, 48)
                  case
                    timestamp.is_at_or_after(now, delivered_at)
                    && timestamp.is_at_or_before(now, window_end)
                  {
                    False ->
                      Error(OutsideRefundWindow(
                        from: delivered_at,
                        to: window_end,
                      ))
                    True ->
                      case
                        list.find(order.lines, fn(l) {
                          l.product_code == product_code
                        })
                      {
                        Error(Nil) -> Error(ProductNotOnOrder)
                        Ok(line) -> {
                          let final_amt =
                            option.unwrap(line.final_amount_cents, 0)
                          case final_amt >= 1 {
                            False -> Error(NothingCharged)
                            True -> {
                              let already =
                                list.any(order.refunds, fn(r) {
                                  case r.cause {
                                    LineRefund(product_code: pc, ..) ->
                                      pc == product_code
                                    DeliveryRefund -> False
                                  }
                                })
                              case already {
                                True -> Error(LineAlreadyRefunded)
                                False -> {
                                  let refund =
                                    RefundRecord(
                                      reference: refund_reference,
                                      amount_cents: final_amt,
                                      cause: LineRefund(product_code:, reason:),
                                      granted_at: now,
                                      stage: RefundGranted,
                                    )
                                  let updated =
                                    Order(
                                      ..order,
                                      refunds: list.append(order.refunds, [
                                        refund,
                                      ]),
                                      history: append_history(
                                        order.history,
                                        "Refund Granted",
                                        now,
                                      ),
                                    )
                                  Ok(#(
                                    updated,
                                    refund,
                                    RefundGrantedEvent(
                                      order.order_number,
                                      refund,
                                      now,
                                    ),
                                  ))
                                }
                              }
                            }
                          }
                        }
                      }
                  }
                }
                other -> Error(OrderNotDelivered(stage_name(other)))
              }
          }
      }
  }
}

/// ORD-R001 Confirm order on Payment Authorized.
pub fn confirm(
  order: Order,
  authorized_cents: Int,
  occurred_at: Timestamp,
) -> #(Order, List(OrderingEvent)) {
  let history = append_history(order.history, "Payment Authorized", occurred_at)
  case order.stage {
    AwaitingPayment -> {
      let next_payment =
        PaymentFacts(
          ..order.payment,
          status: PaymentAuthorized,
          authorized_cents: Some(authorized_cents),
        )
      let updated =
        Order(
          ..order,
          stage: Confirmed(confirmed_at: occurred_at),
          payment: next_payment,
          history: append_history(history, "Order Confirmed", occurred_at),
        )
      #(updated, [OrderConfirmedEvent(updated)])
    }
    Cancelled(..) -> {
      let next_status = case order.payment.status {
        PaymentOpen | PaymentClosedAtZero -> PaymentAuthorized
        other -> other
      }
      let next_payment =
        PaymentFacts(
          ..order.payment,
          status: next_status,
          authorized_cents: Some(authorized_cents),
        )
      #(Order(..order, payment: next_payment, history:), [])
    }
    _ -> #(Order(..order, history:), [])
  }
}

/// ORD-R002 Cancel lapsed-payment order on Payment Lapsed.
pub fn cancel_lapsed(
  order: Order,
  occurred_at: Timestamp,
) -> #(Order, List(OrderingEvent)) {
  let history = append_history(order.history, "Payment Lapsed", occurred_at)
  case order.stage {
    AwaitingPayment -> {
      let next_payment =
        PaymentFacts(..order.payment, status: PaymentClosedAtZero)
      let updated =
        Order(
          ..order,
          stage: Cancelled(reason: PaymentLapsed, cancelled_at: occurred_at),
          payment: next_payment,
          history: append_history(history, "Order Cancelled", occurred_at),
        )
      #(updated, [
        OrderCancelledEvent(order.order_number, PaymentLapsed, occurred_at),
      ])
    }
    Cancelled(..) -> {
      // Preserve original reason and uniform PaymentClosedAtZero when not yet authorized/voided
      let next_payment = case order.payment.status {
        PaymentOpen ->
          PaymentFacts(..order.payment, status: PaymentClosedAtZero)
        _ -> order.payment
      }
      #(Order(..order, payment: next_payment, history:), [])
    }
    _ -> #(Order(..order, history:), [])
  }
}

/// ORD-R003 Cancel unfulfillable order on Shipment Unfulfillable.
pub fn cancel_unfulfillable(
  order: Order,
  occurred_at: Timestamp,
) -> #(Order, List(OrderingEvent)) {
  let history =
    append_history(order.history, "Shipment Unfulfillable", occurred_at)
  case order.stage {
    Confirmed(..) -> {
      let updated =
        Order(
          ..order,
          stage: Cancelled(
            reason: ShipmentUnfulfillable,
            cancelled_at: occurred_at,
          ),
          history: append_history(history, "Order Cancelled", occurred_at),
        )
      #(updated, [
        OrderCancelledEvent(
          order.order_number,
          ShipmentUnfulfillable,
          occurred_at,
        ),
      ])
    }
    _ -> #(Order(..order, history:), [])
  }
}

/// ORD-R004 Finalize order total on Shipment Picked.
pub fn finalize_total(
  order: Order,
  picked_by_code: Dict(String, PickedQuantity),
  occurred_at: Timestamp,
) -> #(Order, List(OrderingEvent)) {
  let history = append_history(order.history, "Shipment Picked", occurred_at)
  case order.stage {
    Confirmed(confirmed_at:) -> {
      let exact_final =
        list.map(order.lines, fn(line) {
          let picked =
            dict.get(picked_by_code, line.product_code)
            |> option.from_result
            |> option.unwrap(zero_picked_for(line.selling_method))
          pricing.exact_picked_millicents(line.agreed_price_cents, picked)
        })
      let #(final_merch_total, final_line_amounts) =
        pricing.allocate_line_amounts(exact_final)
      let final_total = final_merch_total + order.delivery_fee_cents
      let updated_lines =
        list.map2(order.lines, final_line_amounts, fn(line, amt) {
          let picked =
            dict.get(picked_by_code, line.product_code)
            |> option.from_result
            |> option.unwrap(zero_picked_for(line.selling_method))
          OrderLine(
            ..line,
            picked_quantity: Some(picked),
            final_amount_cents: Some(amt),
          )
        })
      let updated =
        Order(
          ..order,
          lines: updated_lines,
          stage: Finalized(
            confirmed_at:,
            final_merchandise_total_cents: final_merch_total,
            final_total_cents: final_total,
          ),
          history: append_history(history, "Order Total Finalized", occurred_at),
        )
      #(updated, [OrderTotalFinalizedEvent(updated, occurred_at)])
    }
    _ -> #(Order(..order, history:), [])
  }
}

fn zero_picked_for(method: SellingMethod) -> PickedQuantity {
  case method {
    Weighed -> PickedGrams(0)
    Unit -> PickedPieces(0)
  }
}

/// ORD-R005 Record dispatch on Shipment Dispatched.
pub fn record_dispatch(
  order: Order,
  carrier_id: String,
  tracking_number: String,
  handed_over_at: Timestamp,
  occurred_at: Timestamp,
) -> Order {
  let history =
    append_history(order.history, "Shipment Dispatched", occurred_at)
  case order.stage {
    Finalized(confirmed_at:, final_merchandise_total_cents:, final_total_cents:) ->
      Order(
        ..order,
        stage: Dispatched(
          confirmed_at:,
          final_merchandise_total_cents:,
          final_total_cents:,
          carrier_id:,
          tracking_number:,
          handed_over_at:,
        ),
        history:,
      )
    _ -> Order(..order, history:)
  }
}

/// ORD-R006 Record delivery on Shipment Delivered.
pub fn record_delivery(
  order: Order,
  delivered_at: Timestamp,
  occurred_at: Timestamp,
) -> Order {
  let history = append_history(order.history, "Shipment Delivered", occurred_at)
  case order.stage {
    Dispatched(
      confirmed_at:,
      final_merchandise_total_cents:,
      final_total_cents:,
      carrier_id:,
      tracking_number:,
      handed_over_at:,
    ) ->
      Order(
        ..order,
        stage: Delivered(
          confirmed_at:,
          final_merchandise_total_cents:,
          final_total_cents:,
          carrier_id:,
          tracking_number:,
          handed_over_at:,
          delivered_at:,
        ),
        history:,
      )
    _ -> Order(..order, history:)
  }
}

/// ORD-R007 Record delivery failure on Delivery Failed (BR-ORD-020).
pub fn record_delivery_failure(
  order: Order,
  failure_reason: FailureReason,
  next_refund_reference: fn() -> String,
  occurred_at: Timestamp,
) -> #(Order, List(OrderingEvent)) {
  let history = append_history(order.history, "Delivery Failed", occurred_at)
  case order.stage {
    Dispatched(
      confirmed_at:,
      final_merchandise_total_cents:,
      final_total_cents:,
      carrier_id:,
      tracking_number:,
      handed_over_at:,
    ) -> {
      let grant_delivery_refund = case failure_reason {
        ParcelLost | ParcelDamaged -> final_total_cents >= 1
        RecipientAbsent -> False
      }
      case grant_delivery_refund {
        True -> {
          let ref_id = next_refund_reference()
          let refund =
            RefundRecord(
              reference: ref_id,
              amount_cents: final_total_cents,
              cause: DeliveryRefund,
              granted_at: occurred_at,
              stage: RefundGranted,
            )
          let updated =
            Order(
              ..order,
              stage: Undelivered(
                confirmed_at:,
                final_merchandise_total_cents:,
                final_total_cents:,
                carrier_id:,
                tracking_number:,
                handed_over_at:,
                failure_reason:,
              ),
              refunds: list.append(order.refunds, [refund]),
              history: history
                |> append_history("Order Undelivered", occurred_at)
                |> append_history("Refund Granted", occurred_at),
            )
          #(updated, [
            OrderUndeliveredEvent(
              order.order_number,
              failure_reason,
              Some(#(ref_id, final_total_cents)),
              occurred_at,
            ),
            RefundGrantedEvent(order.order_number, refund, occurred_at),
          ])
        }
        False -> {
          let updated =
            Order(
              ..order,
              stage: Undelivered(
                confirmed_at:,
                final_merchandise_total_cents:,
                final_total_cents:,
                carrier_id:,
                tracking_number:,
                handed_over_at:,
                failure_reason:,
              ),
              history: append_history(history, "Order Undelivered", occurred_at),
            )
          #(updated, [
            OrderUndeliveredEvent(
              order.order_number,
              failure_reason,
              None,
              occurred_at,
            ),
          ])
        }
      }
    }
    _ -> #(Order(..order, history:), [])
  }
}

/// ORD-R008 Record billing facts (Payment Declined, Payment Captured, Payment Voided).
pub fn record_payment_declined(
  order: Order,
  reason: String,
  occurred_at: Timestamp,
) -> Order {
  let next_payment =
    PaymentFacts(..order.payment, latest_decline_reason: Some(reason))
  Order(
    ..order,
    payment: next_payment,
    history: append_history(order.history, "Payment Declined", occurred_at),
  )
}

pub fn record_payment_captured(
  order: Order,
  captured_cents: Int,
  released_cents: Int,
  occurred_at: Timestamp,
) -> Order {
  let next_payment =
    PaymentFacts(
      ..order.payment,
      status: PaymentCaptured,
      captured_cents: Some(captured_cents),
      released_cents: Some(released_cents),
    )
  Order(
    ..order,
    payment: next_payment,
    history: append_history(order.history, "Payment Captured", occurred_at),
  )
}

pub fn record_payment_voided(
  order: Order,
  released_cents: Int,
  occurred_at: Timestamp,
) -> Order {
  let next_payment =
    PaymentFacts(
      ..order.payment,
      status: PaymentVoided,
      released_cents: Some(released_cents),
    )
  Order(
    ..order,
    payment: next_payment,
    history: append_history(order.history, "Payment Voided", occurred_at),
  )
}

/// ORD-R009 Record refund payout (Payment Refunded).
pub fn record_refund_paid(
  order: Order,
  refund_reference: String,
  occurred_at: Timestamp,
) -> Order {
  let updated_refunds =
    list.map(order.refunds, fn(r) {
      case r.reference == refund_reference, r.stage {
        True, RefundGranted -> RefundRecord(..r, stage: RefundPaid(occurred_at))
        _, _ -> r
      }
    })
  Order(
    ..order,
    refunds: updated_refunds,
    history: append_history(order.history, "Payment Refunded", occurred_at),
  )
}

/// Returns the latest `occurred_at` across all recorded history entries (FR-GEN-012, FR-GEN-013).
pub fn latest_event_at(order: Order) -> Option(Timestamp) {
  list.fold(order.history, None, fn(acc, h) {
    case acc {
      None -> Some(h.occurred_at)
      Some(best) ->
        case timestamp.is_after(h.occurred_at, best) {
          True -> Some(h.occurred_at)
          False -> Some(best)
        }
    }
  })
}

fn append_history(
  history: List(HistoryEntry),
  event: String,
  occurred_at: Timestamp,
) -> List(HistoryEntry) {
  list.append(history, [HistoryEntry(event:, occurred_at:)])
  |> list.sort(fn(a, b) { timestamp.compare(a.occurred_at, b.occurred_at) })
}

pub fn format_order_number(seq: Int) -> String {
  "O-" <> int.to_string(seq)
}

pub fn format_refund_reference(seq: Int) -> String {
  "REF-" <> int.to_string(seq)
}

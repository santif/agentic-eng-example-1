//// Ordering event bus subscription wiring Billing and Shipping events into ORD-R001..R009.
//// @implements ORD-R001, ORD-R002, ORD-R003, ORD-R004, ORD-R005, ORD-R006, ORD-R007, ORD-R008, ORD-R009, ADR-0006

import memstore/bus.{
  type Message, type Subscription, Reject, Retry, Subscription,
}
import ordering/application/ports.{type IncomingEvent, type OrderingDeps}
import ordering/application/use_cases
import ordering/infra/messaging/events_dto

pub fn subscription(deps: OrderingDeps) -> Subscription {
  Subscription(name: "ordering", handlers: [
    #(
      "billing.payment-authorized",
      handle_with(deps, events_dto.decode_payment_authorized),
    ),
    #(
      "billing.payment-declined",
      handle_with(deps, events_dto.decode_payment_declined),
    ),
    #(
      "billing.payment-lapsed",
      handle_with(deps, events_dto.decode_payment_lapsed),
    ),
    #(
      "billing.payment-captured",
      handle_with(deps, events_dto.decode_payment_captured),
    ),
    #(
      "billing.payment-voided",
      handle_with(deps, events_dto.decode_payment_voided),
    ),
    #(
      "billing.payment-refunded",
      handle_with(deps, events_dto.decode_payment_refunded),
    ),
    #(
      "shipping.shipment-picked",
      handle_with(deps, events_dto.decode_shipment_picked),
    ),
    #(
      "shipping.shipment-unfulfillable",
      handle_with(deps, events_dto.decode_shipment_unfulfillable),
    ),
    #(
      "shipping.shipment-dispatched",
      handle_with(deps, events_dto.decode_shipment_dispatched),
    ),
    #(
      "shipping.shipment-delivered",
      handle_with(deps, events_dto.decode_shipment_delivered),
    ),
    #(
      "shipping.delivery-failed",
      handle_with(deps, events_dto.decode_delivery_failed),
    ),
  ])
}

fn handle_with(
  deps: OrderingDeps,
  decoder: fn(String) -> Result(IncomingEvent, String),
) -> fn(Message) -> Result(Nil, bus.HandlingError) {
  fn(msg: Message) {
    case decoder(msg.payload) {
      Error(reason) -> Error(Reject(reason))
      Ok(incoming) ->
        case use_cases.handle_event(deps, incoming) {
          Ok(Nil) -> Ok(Nil)
          Error(reason) -> Error(Retry(reason))
        }
    }
  }
}

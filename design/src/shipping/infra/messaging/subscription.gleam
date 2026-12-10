//// Shipping event bus subscription wiring Ordering events into SHP-R001 and SHP-R002.
//// @implements SHP-R001, SHP-R002, ADR-0006

import memstore/bus.{
  type Message, type Subscription, Reject, Retry, Subscription,
}
import shipping/application/ports.{type IncomingEvent, type ShippingDeps}
import shipping/application/use_cases
import shipping/infra/messaging/events_dto

pub fn subscription(deps: ShippingDeps) -> Subscription {
  Subscription(name: "shipping", handlers: [
    #(
      "ordering.order-confirmed",
      handle_with(deps, events_dto.decode_order_confirmed),
    ),
    #(
      "ordering.order-cancelled",
      handle_with(deps, events_dto.decode_order_cancelled),
    ),
  ])
}

fn handle_with(
  deps: ShippingDeps,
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

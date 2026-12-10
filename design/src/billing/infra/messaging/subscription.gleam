//// Billing event bus subscription wiring Ordering events into BIL-R001..R004.
//// @implements BIL-R001, BIL-R002, BIL-R003, BIL-R004, ADR-0006

import billing/application/ports.{type BillingDeps, type IncomingEvent}
import billing/application/use_cases
import billing/infra/messaging/events_dto
import memstore/bus.{
  type Message, type Subscription, Reject, Retry, Subscription,
}

pub fn subscription(deps: BillingDeps) -> Subscription {
  Subscription(name: "billing", handlers: [
    #(
      "ordering.order-placed",
      handle_with(deps, events_dto.decode_order_placed),
    ),
    #(
      "ordering.order-cancelled",
      handle_with(deps, events_dto.decode_order_cancelled),
    ),
    #(
      "ordering.order-total-finalized",
      handle_with(deps, events_dto.decode_order_total_finalized),
    ),
    #(
      "ordering.refund-granted",
      handle_with(deps, events_dto.decode_refund_granted),
    ),
  ])
}

fn handle_with(
  deps: BillingDeps,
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

//// Shipping event JSON encoders (published) and decoders (consumed from Ordering).
//// @implements FR-SHP-001, FR-SHP-003, FR-SHP-005, FR-SHP-006, FR-SHP-007, ADR-0004, ADR-0006

import gleam/dynamic/decode
import gleam/json.{type Json}
import gleam/option.{None}
import shipping/application/ports.{
  type IncomingEvent, OrderCancelledIn, OrderConfirmedIn,
}
import shipping/domain/shipment.{
  type Quantity, type ShippingEvent, DeliveryAddress, DeliveryFailedEvent, Grams,
  Pieces, ShipmentDeliveredEvent, ShipmentDispatchedEvent, ShipmentLine,
  ShipmentPickedEvent, ShipmentUnfulfillableEvent, Unit, Weighed,
}
import shop/event_envelope
import timekit/calendar
import timekit/timestamp

pub fn encode_event(
  event_id: String,
  event: ShippingEvent,
) -> #(String, String, String) {
  case event {
    ShipmentPickedEvent(order_number:, lines:, occurred_at:) -> #(
      "shipping.shipment-picked",
      order_number,
      event_envelope.encode(
        event_id,
        "shipment-picked",
        order_number,
        occurred_at,
        json.object([
          #(
            "lines",
            json.array(lines, fn(pair) {
              json.object([
                #("product_code", json.string(pair.0)),
                #("picked_quantity", encode_quantity(pair.1)),
              ])
            }),
          ),
        ]),
      ),
    )

    ShipmentUnfulfillableEvent(order_number:, occurred_at:) -> #(
      "shipping.shipment-unfulfillable",
      order_number,
      event_envelope.encode(
        event_id,
        "shipment-unfulfillable",
        order_number,
        occurred_at,
        json.object([]),
      ),
    )

    ShipmentDispatchedEvent(
      order_number:,
      carrier_id:,
      tracking_number:,
      handed_over_at:,
      occurred_at:,
    ) -> #(
      "shipping.shipment-dispatched",
      order_number,
      event_envelope.encode(
        event_id,
        "shipment-dispatched",
        order_number,
        occurred_at,
        json.object([
          #("carrier_id", json.string(carrier_id)),
          #("tracking_number", json.string(tracking_number)),
          #(
            "handed_over_at",
            json.string(timestamp.to_rfc3339_utc(handed_over_at)),
          ),
        ]),
      ),
    )

    ShipmentDeliveredEvent(order_number:, delivered_at:, occurred_at:) -> #(
      "shipping.shipment-delivered",
      order_number,
      event_envelope.encode(
        event_id,
        "shipment-delivered",
        order_number,
        occurred_at,
        json.object([
          #("delivered_at", json.string(timestamp.to_rfc3339_utc(delivered_at))),
        ]),
      ),
    )

    DeliveryFailedEvent(order_number:, failure_reason:, occurred_at:) -> #(
      "shipping.delivery-failed",
      order_number,
      event_envelope.encode(
        event_id,
        "delivery-failed",
        order_number,
        occurred_at,
        json.object([
          #(
            "failure_reason",
            json.string(shipment.failure_reason_to_string(failure_reason)),
          ),
        ]),
      ),
    )
  }
}

pub fn decode_order_confirmed(
  payload: String,
) -> Result(IncomingEvent, String) {
  let qty_decoder =
    decode.one_of(
      {
        use g <- decode.field("grams", decode.int)
        decode.success(Grams(g))
      },
      [
        {
          use p <- decode.field("pieces", decode.int)
          decode.success(Pieces(p))
        },
      ],
    )
  let line_decoder = {
    use product_code <- decode.field("product_code", decode.string)
    use product_name <- decode.field("product_name", decode.string)
    use sm_str <- decode.field("selling_method", decode.string)
    use req_qty <- decode.field("requested_quantity", qty_decoder)
    let sm = case sm_str {
      "unit" -> Unit
      _ -> Weighed
    }
    decode.success(ShipmentLine(
      product_code:,
      product_name:,
      selling_method: sm,
      requested_quantity: req_qty,
      picked_quantity: None,
    ))
  }
  let addr_decoder = {
    use recipient_name <- decode.field("recipient_name", decode.string)
    use street_and_number <- decode.field("street_and_number", decode.string)
    use city <- decode.field("city", decode.string)
    use postcode <- decode.field("postcode", decode.string)
    decode.success(DeliveryAddress(
      recipient_name:,
      street_and_number:,
      city:,
      postcode:,
    ))
  }
  let d = {
    use date_str <- decode.field("delivery_date", decode.string)
    use cut_off_str <- decode.field("order_cut_off", decode.string)
    use addr <- decode.field("delivery_address", addr_decoder)
    use delivery_note <- decode.optional_field(
      "delivery_note",
      None,
      decode.optional(decode.string),
    )
    use lines <- decode.field("lines", decode.list(line_decoder))
    decode.success(#(date_str, cut_off_str, addr, delivery_note, lines))
  }
  case event_envelope.decode_envelope(payload, "order-confirmed", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      case calendar.parse(env.data.0), timestamp.parse(env.data.1) {
        Ok(delivery_date), Ok(order_cut_off) ->
          Ok(OrderConfirmedIn(
            event_id: env.event_id,
            order_number: env.order_number,
            delivery_date:,
            order_cut_off:,
            delivery_address: env.data.2,
            delivery_note: env.data.3,
            lines: env.data.4,
          ))
        _, _ -> Error("invalid delivery_date or order_cut_off")
      }
  }
}

pub fn decode_order_cancelled(
  payload: String,
) -> Result(IncomingEvent, String) {
  let d = decode.success(Nil)
  case event_envelope.decode_envelope(payload, "order-cancelled", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      Ok(OrderCancelledIn(
        event_id: env.event_id,
        order_number: env.order_number,
      ))
  }
}

fn encode_quantity(q: Quantity) -> Json {
  case q {
    Grams(g) -> json.object([#("grams", json.int(g))])
    Pieces(p) -> json.object([#("pieces", json.int(p))])
  }
}

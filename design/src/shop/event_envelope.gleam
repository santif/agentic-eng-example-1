//// Common event envelope shared across context infra boundaries.
//// @implements FR-GEN-005, FR-GEN-007, FR-GEN-011, ADR-0006, ADR-0011

import gleam/dynamic/decode
import gleam/json.{type Json}
import timekit/timestamp.{type Timestamp}

pub type Envelope(data) {
  Envelope(
    event_id: String,
    event_type: String,
    order_number: String,
    occurred_at: Timestamp,
    data: data,
  )
}

pub fn encode(
  event_id: String,
  event_type: String,
  order_number: String,
  occurred_at: Timestamp,
  data: Json,
) -> String {
  json.object([
    #("event_id", json.string(event_id)),
    #("event_type", json.string(event_type)),
    #("order_number", json.string(order_number)),
    #("occurred_at", json.string(timestamp.to_rfc3339_utc(occurred_at))),
    #("data", data),
  ])
  |> json.to_string
}

pub fn decode_envelope(
  payload: String,
  expected_event_type: String,
  data_decoder: decode.Decoder(data),
) -> Result(Envelope(data), String) {
  let raw_decoder = {
    use event_id <- decode.field("event_id", decode.string)
    use event_type <- decode.field("event_type", decode.string)
    use order_number <- decode.field("order_number", decode.string)
    use occurred_at_str <- decode.field("occurred_at", decode.string)
    use data <- decode.field("data", data_decoder)
    decode.success(#(event_id, event_type, order_number, occurred_at_str, data))
  }
  case json.parse(payload, raw_decoder) {
    Error(_) -> Error("malformed event envelope JSON")
    Ok(#(event_id, event_type, order_number, occurred_at_str, data)) ->
      case event_type == expected_event_type {
        False ->
          Error(
            "unexpected event_type '"
            <> event_type
            <> "', expected '"
            <> expected_event_type
            <> "'",
          )
        True ->
          case timestamp.parse(occurred_at_str) {
            Error(e) -> Error("invalid occurred_at: " <> e)
            Ok(occurred_at) ->
              Ok(Envelope(
                event_id:,
                event_type:,
                order_number:,
                occurred_at:,
                data:,
              ))
          }
      }
  }
}

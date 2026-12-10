//// Scriptable in-memory payment provider simulator honoring ADR-0007 and payment-provider.openapi.yaml.
//// @implements BR-BIL-008, ADR-0007

import billing/application/ports.{type PaymentProviderPort, PaymentProviderPort}
import billing/domain/payment.{
  type ProviderInstruction, type ProviderReply, AuthorizeInstruction,
  CaptureInstruction, PayOutInstruction, ProviderAccepted, ProviderConflict,
  ProviderDeclined, ProviderNotFound, ProviderPending, VoidInstruction,
}
import gleam/dict.{type Dict}
import gleam/dynamic/decode
import gleam/json.{type Json}
import gleam/list
import gleam/option.{None, Some}
import memstore/store.{type Store}
import timekit/clock.{type Clock}
import timekit/timestamp

type RecordedInstruction {
  RecordedInstruction(instruction: ProviderInstruction, outcome: ProviderReply)
}

type ProviderState {
  ProviderState(
    recorded: Dict(String, RecordedInstruction),
    scripted_by_method: Dict(String, ProviderReply),
    scripted_by_id: Dict(String, List(ProviderReply)),
    received_log: List(ProviderInstruction),
  )
}

pub opaque type SimulatedProvider {
  SimulatedProvider(cell: Store(ProviderState), clock: Clock)
}

pub fn new(clock: Clock) -> SimulatedProvider {
  SimulatedProvider(
    cell: store.new(
      ProviderState(
        recorded: dict.new(),
        scripted_by_method: dict.new(),
        scripted_by_id: dict.new(),
        received_log: [],
      ),
    ),
    clock:,
  )
}

pub fn stop(sim: SimulatedProvider) -> Nil {
  store.stop(sim.cell)
}

/// Scripts the reply for any authorization attempt using `payment_method`.
pub fn script_method(
  sim: SimulatedProvider,
  payment_method: String,
  reply: ProviderReply,
) -> Nil {
  let _ =
    store.transact(sim.cell, fn(s) {
      Ok(#(
        ProviderState(
          ..s,
          scripted_by_method: dict.insert(
            s.scripted_by_method,
            payment_method,
            reply,
          ),
        ),
        Nil,
      ))
    })
  Nil
}

/// Scripts a sequence of replies for a specific permanent instruction identifier
/// (first reply on initial PUT, subsequent replies on GET inquiries / retries).
pub fn script_instruction(
  sim: SimulatedProvider,
  instruction_id: String,
  replies: List(ProviderReply),
) -> Nil {
  let _ =
    store.transact(sim.cell, fn(s) {
      Ok(#(
        ProviderState(
          ..s,
          scripted_by_id: dict.insert(s.scripted_by_id, instruction_id, replies),
        ),
        Nil,
      ))
    })
  Nil
}

pub fn received_instructions(
  sim: SimulatedProvider,
) -> List(ProviderInstruction) {
  store.snapshot(sim.cell).received_log
}

pub fn as_port(sim: SimulatedProvider) -> PaymentProviderPort {
  PaymentProviderPort(
    instruct: fn(instr) { handle_put(sim, instr) },
    inquire: fn(id) { handle_get(sim, id) },
  )
}

fn handle_put(
  sim: SimulatedProvider,
  instr: ProviderInstruction,
) -> ProviderReply {
  let now = sim.clock.now()
  let id = instr_id(instr)
  case
    store.transact(sim.cell, fn(s) {
      let s_logged =
        ProviderState(..s, received_log: list.append(s.received_log, [instr]))
      // Check scripted queue for this specific ID first
      case pop_scripted(s_logged, id) {
        #(SomeReply(reply), s2) ->
          case reply {
            // Unavailable / NotFound / Conflict / PermanentError do not store accepted instruction
            payment.ProviderUnavailable(_)
            | ProviderNotFound
            | ProviderConflict(_)
            | payment.ProviderPermanentError(..) -> Ok(#(s2, reply))
            _ ->
              Ok(#(
                ProviderState(
                  ..s2,
                  recorded: dict.insert(
                    s2.recorded,
                    id,
                    RecordedInstruction(instr, reply),
                  ),
                ),
                reply,
              ))
          }
        #(NoReply, s2) ->
          // Enforce idempotence & 409 conflict on existing ID
          case dict.get(s2.recorded, id) {
            Ok(RecordedInstruction(instruction: existing, outcome:)) ->
              case existing == instr {
                True -> Ok(#(s2, outcome))
                False ->
                  Ok(#(
                    s2,
                    ProviderConflict("conflicting parameters for " <> id),
                  ))
              }
            Error(Nil) -> {
              // Enforce valid_until on authorize (ADR-0007)
              let reply = case instr {
                AuthorizeInstruction(payment_method:, valid_until:, ..) ->
                  case timestamp.is_at_or_after(now, valid_until) {
                    True -> ProviderDeclined("instruction expired")
                    False ->
                      case dict.get(s2.scripted_by_method, payment_method) {
                        Ok(r) -> r
                        Error(Nil) -> ProviderAccepted
                      }
                  }
                _ -> ProviderAccepted
              }
              Ok(#(
                ProviderState(
                  ..s2,
                  recorded: dict.insert(
                    s2.recorded,
                    id,
                    RecordedInstruction(instr, reply),
                  ),
                ),
                reply,
              ))
            }
          }
      }
    })
  {
    Ok(r) -> r
    Error(_) -> payment.ProviderUnavailable("simulator unavailable")
  }
}

fn handle_get(sim: SimulatedProvider, id: String) -> ProviderReply {
  case
    store.transact(sim.cell, fn(s) {
      case pop_scripted(s, id) {
        #(SomeReply(reply), s2) -> Ok(#(s2, reply))
        #(NoReply, s2) ->
          case dict.get(s2.recorded, id) {
            Ok(RecordedInstruction(outcome:, ..)) -> Ok(#(s2, outcome))
            Error(Nil) -> Ok(#(s2, ProviderNotFound))
          }
      }
    })
  {
    Ok(r) -> r
    Error(_) -> payment.ProviderUnavailable("simulator unavailable")
  }
}

type PopResult {
  SomeReply(ProviderReply)
  NoReply
}

fn pop_scripted(s: ProviderState, id: String) -> #(PopResult, ProviderState) {
  case dict.get(s.scripted_by_id, id) {
    Ok([first, ..rest]) -> #(
      SomeReply(first),
      ProviderState(
        ..s,
        scripted_by_id: dict.insert(s.scripted_by_id, id, rest),
      ),
    )
    _ -> #(NoReply, s)
  }
}

fn instr_id(instr: ProviderInstruction) -> String {
  case instr {
    AuthorizeInstruction(id:, ..) -> id
    CaptureInstruction(id:, ..) -> id
    VoidInstruction(id:, ..) -> id
    PayOutInstruction(id:, ..) -> id
  }
}

/// Wire JSON decoder matching `contracts/external/payment-provider.openapi.yaml` (`InstructionRequest`).
pub fn decode_instruction_request(
  id: String,
  body: String,
) -> Result(ProviderInstruction, String) {
  let kind_decoder = {
    use kind <- decode.field("kind", decode.string)
    use order_number <- decode.field("order_number", decode.string)
    decode.success(#(kind, order_number))
  }
  case json.parse(body, kind_decoder) {
    Error(_) -> Error("invalid instruction request JSON")
    Ok(#("authorize", order_number)) -> {
      let d = {
        use pm <- decode.field("payment_method", decode.string)
        use amt <- decode.field("amount_cents", decode.int)
        use vu <- decode.field("valid_until", decode.string)
        decode.success(#(pm, amt, vu))
      }
      case json.parse(body, d) {
        Error(_) -> Error("invalid authorize instruction fields")
        Ok(#(payment_method, amount_cents, vu_str)) ->
          case timestamp.parse(vu_str) {
            Error(e) -> Error("invalid valid_until: " <> e)
            Ok(valid_until) ->
              Ok(AuthorizeInstruction(
                id:,
                order_number:,
                payment_method:,
                amount_cents:,
                valid_until:,
              ))
          }
      }
    }
    Ok(#("capture", order_number)) -> {
      let d = {
        use amt <- decode.field("amount_cents", decode.int)
        decode.success(amt)
      }
      case json.parse(body, d) {
        Error(_) -> Error("invalid capture instruction fields")
        Ok(amount_cents) ->
          Ok(CaptureInstruction(id:, order_number:, amount_cents:))
      }
    }
    Ok(#("void", order_number)) -> Ok(VoidInstruction(id:, order_number:))
    Ok(#("pay-out", order_number)) -> {
      let d = {
        use refund_reference <- decode.field("refund_reference", decode.string)
        use amt <- decode.field("amount_cents", decode.int)
        decode.success(#(refund_reference, amt))
      }
      case json.parse(body, d) {
        Error(_) -> Error("invalid pay-out instruction fields")
        Ok(#(refund_reference, amount_cents)) ->
          Ok(PayOutInstruction(
            id:,
            order_number:,
            refund_reference:,
            amount_cents:,
          ))
      }
    }
    Ok(#(other, _)) -> Error("unknown instruction kind: " <> other)
  }
}

/// Wire JSON decoder matching `contracts/external/payment-provider.openapi.yaml` (`InstructionReply`).
pub fn decode_instruction_reply(
  body: String,
) -> Result(#(String, ProviderReply), String) {
  let d = {
    use id <- decode.field("identifier", decode.string)
    use status <- decode.field("status", decode.string)
    use reason <- decode.optional_field(
      "decline_reason",
      None,
      decode.optional(decode.string),
    )
    decode.success(#(id, status, reason))
  }
  case json.parse(body, d) {
    Error(_) -> Error("invalid instruction reply JSON")
    Ok(#(id, "accepted", _)) -> Ok(#(id, ProviderAccepted))
    Ok(#(id, "declined", Some(reason))) -> Ok(#(id, ProviderDeclined(reason)))
    Ok(#(_, "declined", None)) -> Error("declined reply missing decline_reason")
    Ok(#(id, "pending", _)) -> Ok(#(id, ProviderPending))
    Ok(#(_, other, _)) -> Error("unknown instruction reply status: " <> other)
  }
}

/// Wire JSON encoder matching `contracts/external/payment-provider.openapi.yaml` (`InstructionRequest`).
pub fn encode_instruction_request(instr: ProviderInstruction) -> Json {
  case instr {
    AuthorizeInstruction(
      order_number:,
      payment_method:,
      amount_cents:,
      valid_until:,
      ..,
    ) ->
      json.object([
        #("kind", json.string("authorize")),
        #("order_number", json.string(order_number)),
        #("payment_method", json.string(payment_method)),
        #("amount_cents", json.int(amount_cents)),
        #("valid_until", json.string(timestamp.to_rfc3339_utc(valid_until))),
      ])
    CaptureInstruction(order_number:, amount_cents:, ..) ->
      json.object([
        #("kind", json.string("capture")),
        #("order_number", json.string(order_number)),
        #("amount_cents", json.int(amount_cents)),
      ])
    VoidInstruction(order_number:, ..) ->
      json.object([
        #("kind", json.string("void")),
        #("order_number", json.string(order_number)),
      ])
    PayOutInstruction(order_number:, refund_reference:, amount_cents:, ..) ->
      json.object([
        #("kind", json.string("pay-out")),
        #("order_number", json.string(order_number)),
        #("refund_reference", json.string(refund_reference)),
        #("amount_cents", json.int(amount_cents)),
      ])
  }
}

/// Wire JSON encoder matching `contracts/external/payment-provider.openapi.yaml` (`InstructionReply`).
pub fn encode_instruction_reply(
  identifier: String,
  reply: ProviderReply,
) -> Json {
  case reply {
    ProviderAccepted ->
      json.object([
        #("identifier", json.string(identifier)),
        #("status", json.string("accepted")),
      ])
    ProviderDeclined(reason) ->
      json.object([
        #("identifier", json.string(identifier)),
        #("status", json.string("declined")),
        #("decline_reason", json.string(reason)),
      ])
    ProviderPending ->
      json.object([
        #("identifier", json.string(identifier)),
        #("status", json.string("pending")),
      ])
    _ ->
      json.object([
        #("identifier", json.string(identifier)),
        #("status", json.string("pending")),
      ])
  }
}

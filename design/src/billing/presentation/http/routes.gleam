//// Billing HTTP presentation layer (UC-002).
//// @implements UC-002, FR-BIL-002, FR-GEN-001, FR-GEN-002, ADR-0004, ADR-0005

import billing/application/ports.{type BillingDeps}
import billing/application/use_cases.{PayFailed, PayRequestConflict}
import billing/domain/payment.{
  type AttemptSummary, EarlierAttemptAwaitingReply, PaymentClosedToAttempts,
  PaymentCutOffReached, PaymentMethodBlank, PaymentPending,
}
import gleam/dict
import gleam/dynamic/decode
import gleam/json.{type Json}
import gleam/list
import gleam/option.{None, Some}
import httpkit/request.{type Request, Post}
import httpkit/response.{type Response}
import httpkit/router.{type Route, Route}
import timekit/timestamp
import workflow/command.{Refusal, Unavailable}

pub fn routes(deps: BillingDeps) -> List(Route) {
  [
    Route(
      method: Post,
      pattern: "/billing/payments/{order_number}/attempts",
      handler: fn(req, params) {
        let assert Ok(onum) = dict.get(params, "order_number")
        handle_pay(deps, req, onum)
      },
    ),
  ]
}

fn handle_pay(
  deps: BillingDeps,
  req: Request,
  order_number: String,
) -> Response {
  case request.non_blank_header(req, "x-customer-id") {
    None -> response.refusal(401, "requester-not-identified")
    Some(customer_id) ->
      case request.non_blank_header(req, "idempotency-key") {
        None -> response.refusal(400, "request-identifier-blank")
        Some(request_id) ->
          case request.is_json_content_type(req) {
            False -> response.refusal(415, "unsupported-media-type")
            True ->
              case decode_payment_attempt_body(req.body) {
                Error(_) -> response.refusal(400, "request-unreadable")
                Ok(payment_method) ->
                  case
                    use_cases.pay_for_order(
                      deps,
                      customer_id,
                      request_id,
                      order_number,
                      payment_method,
                    )
                  {
                    Ok(#(status, summary)) ->
                      response.json(status, encode_attempt_summary(summary))
                    Error(Unavailable(_)) ->
                      response.refusal(503, "billing-unavailable")
                    Error(Refusal(PayRequestConflict)) ->
                      response.refusal(409, "request-identifier-conflict")
                    Error(Refusal(PayFailed(PaymentMethodBlank))) ->
                      response.refusal(422, "payment-method-blank")
                    Error(Refusal(PayFailed(PaymentPending))) ->
                      response.refusal(404, "payment-pending")
                    Error(Refusal(PayFailed(PaymentClosedToAttempts(stage)))) ->
                      response.refusal_with_fields(
                        409,
                        "payment-closed-to-attempts",
                        [#("payment_stage", json.string(stage))],
                      )
                    Error(Refusal(PayFailed(EarlierAttemptAwaitingReply))) ->
                      response.refusal(409, "earlier-attempt-awaiting-reply")
                    Error(Refusal(PayFailed(PaymentCutOffReached(cut_off)))) ->
                      response.refusal_with_fields(
                        409,
                        "order-cut-off-reached",
                        [
                          #(
                            "order_cut_off",
                            json.string(timestamp.to_rfc3339_utc(cut_off)),
                          ),
                        ],
                      )
                  }
              }
          }
      }
  }
}

pub fn decode_payment_attempt_body(body: String) -> Result(String, String) {
  let d = {
    use pm <- decode.field("payment_method", decode.string)
    decode.success(pm)
  }
  case json.parse(body, d) {
    Ok(pm) -> Ok(pm)
    Error(_) -> Error("request-unreadable")
  }
}

pub fn encode_attempt_summary(summary: AttemptSummary) -> Json {
  let auth_field = case summary.authorized_cents {
    Some(c) -> [#("authorized_cents", json.int(c))]
    None -> []
  }
  let decl_field = case summary.decline_reason {
    Some(r) -> [#("decline_reason", json.string(r))]
    None -> []
  }
  json.object(
    list.flatten([
      [
        #("order_number", json.string(summary.order_number)),
        #("attempt_status", json.string(summary.attempt_status)),
      ],
      auth_field,
      decl_field,
    ]),
  )
}

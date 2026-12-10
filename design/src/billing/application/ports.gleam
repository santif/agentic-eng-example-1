//// Billing application ports and command/reaction/provider contracts.
//// @implements UC-002, UC-004, BIL-R001, BIL-R002, BIL-R003, BIL-R004, ADR-0003, ADR-0007

import billing/domain/payment.{
  type AttemptRefusal, type AttemptSummary, type BillingEvent, type Escalation,
  type Payment, type ProviderInstruction, type ProviderReply,
}
import gleam/dict.{type Dict}
import gleam/option.{type Option}
import timekit/clock.{type Clock}
import timekit/timestamp.{type Timestamp}
import workflow/commit.{type CommitError}
import workflow/fingerprint.{StrVal}

pub type JournalEntry {
  JournalEntry(fingerprint: String, attempt_id: String, summary: AttemptSummary)
}

pub type BillingSnapshot {
  BillingSnapshot(
    payments: Dict(String, Payment),
    journal: Dict(#(String, String), JournalEntry),
    handled_events: List(String),
    escalations: List(Escalation),
    pending_reissues: Dict(String, ProviderInstruction),
  )
}

pub type TxOutput(a) {
  TxOutput(next: BillingSnapshot, events: List(BillingEvent), value: a)
}

pub type PayTxError {
  PayDomainRefusal(AttemptRefusal)
  PayIdempotenceConflict
  PayCommit(CommitError)
}

pub type BillingStore {
  BillingStore(
    read_snapshot: fn() -> Result(BillingSnapshot, String),
    transact_pay: fn(
      fn(BillingSnapshot) -> Result(TxOutput(PayTxValue), PayTxError),
    ) -> Result(PayTxValue, PayTxError),
    transact_state: fn(
      fn(BillingSnapshot) ->
        Result(TxOutput(List(ProviderInstruction)), CommitError),
    ) -> Result(List(ProviderInstruction), CommitError),
  )
}

pub type PayTxValue {
  ReplayedAttempt(AttemptSummary)
  StartedAttempt(attempt_id: String, instruction: ProviderInstruction)
}

pub type PaymentProviderPort {
  PaymentProviderPort(
    instruct: fn(ProviderInstruction) -> ProviderReply,
    inquire: fn(String) -> ProviderReply,
  )
}

pub type IncomingEvent {
  OrderPlacedIn(
    event_id: String,
    order_number: String,
    customer_id: String,
    maximum_total_cents: Int,
    order_cut_off: Timestamp,
  )
  OrderCancelledIn(event_id: String, order_number: String)
  OrderTotalFinalizedIn(
    event_id: String,
    order_number: String,
    final_total_cents: Int,
  )
  RefundGrantedIn(
    event_id: String,
    order_number: String,
    refund_reference: String,
    amount_cents: Int,
  )
}

pub type BillingDeps {
  BillingDeps(
    store: BillingStore,
    provider: PaymentProviderPort,
    clock: Clock,
    provider_request_ttl_seconds: Int,
    clock_skew_margin_seconds: Int,
  )
}

pub fn pay_fingerprint(order_number: String, payment_method: String) -> String {
  fingerprint.digest("pay-for-order", [
    #("order_number", StrVal(order_number)),
    #("payment_method", StrVal(payment_method)),
  ])
}

pub fn lookup_journal(
  snap: BillingSnapshot,
  requester: String,
  request_id: String,
) -> Option(JournalEntry) {
  dict.get(snap.journal, #(requester, request_id)) |> option.from_result
}

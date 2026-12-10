//// Notifications domain model: Recipient state machine, waiting outside news,
//// window classification (BR-NTF-003), and pure letter composition (NTF-R001..NTF-R009).
//// @implements BR-NTF-001, BR-NTF-002, BR-NTF-003, NTF-R001, NTF-R002, NTF-R003, NTF-R004, NTF-R005, NTF-R006, NTF-R007, NTF-R008, NTF-R009, FR-NTF-001, FR-NTF-002, FR-NTF-003, FR-NTF-004, FR-NTF-005, FR-NTF-006, FR-NTF-007, FR-NTF-008, FR-NTF-009

import gleam/int
import gleam/list
import gleam/option.{type Option, None, Some}
import gleam/string
import timekit/calendar.{EuropeLondon}
import timekit/timestamp.{type Timestamp}

pub type ActionWindow {
  WindowOpenUntil(order_cut_off: Timestamp)
  WindowClosed
}

pub type WaitingNews {
  WaitingPaymentDeclined(
    event_id: String,
    decline_reason: String,
    occurred_at: Timestamp,
  )
  WaitingPaymentRefunded(
    event_id: String,
    amount_cents: Int,
    occurred_at: Timestamp,
  )
  WaitingShipmentDispatched(
    event_id: String,
    carrier_id: String,
    tracking_number: String,
    occurred_at: Timestamp,
  )
  WaitingShipmentDelivered(
    event_id: String,
    delivered_at: Timestamp,
    occurred_at: Timestamp,
  )
}

pub type RecipientStanding {
  Unknown(waiting: List(WaitingNews))
  Active(email_address: String, order_cut_off: Timestamp)
  OfCancelledOrder(email_address: String, order_cut_off: Timestamp)
}

pub type Recipient {
  Recipient(order_number: String, standing: RecipientStanding)
}

pub type LetterKind {
  AwaitingPaymentLetter
  AttemptDeclinedLetter
  ConfirmedLetter
  CancelledLetter
  TotalFinalizedLetter
  DispatchedLetter
  DeliveredLetter
  UndeliveredLetter
  RefundedLetter
}

pub type NotificationLetter {
  NotificationLetter(
    id: String,
    order_number: String,
    kind: LetterKind,
    event_id: String,
    recipient: String,
    subject: String,
    body: String,
    recorded_at: Timestamp,
  )
}

pub type FinalizedQuantity {
  PickedGrams(Int)
  PickedPieces(Int)
}

pub type FinalizedLineSummary {
  FinalizedLineSummary(
    product_code: String,
    picked_quantity: FinalizedQuantity,
    final_amount_cents: Int,
  )
}

/// Classifies the customer action window against order_cut_off (BR-NTF-003).
pub fn classify_window(
  order_cut_off: Timestamp,
  event_occurred_at: Timestamp,
) -> ActionWindow {
  case timestamp.is_before(event_occurred_at, order_cut_off) {
    True -> WindowOpenUntil(order_cut_off)
    False -> WindowClosed
  }
}

pub fn window_phrase(window: ActionWindow) -> String {
  case window {
    WindowOpenUntil(cut_off) ->
      "open until " <> calendar.format_local(EuropeLondon, cut_off)
    WindowClosed -> "closed"
  }
}

/// NTF-R001 Record recipient and awaiting-payment letter (+ flush waiting news in arrival order, applying BR-NTF-003).
pub fn on_order_placed(
  existing: Option(Recipient),
  order_number: String,
  event_id: String,
  email_address: String,
  estimated_total_cents: Int,
  maximum_total_cents: Int,
  order_cut_off: Timestamp,
  occurred_at: Timestamp,
) -> #(Recipient, List(NotificationLetter)) {
  case existing {
    Some(Recipient(standing: Active(..), ..) as r)
    | Some(Recipient(standing: OfCancelledOrder(..), ..) as r) -> #(r, [])
    other -> {
      let waiting = case other {
        Some(Recipient(standing: Unknown(w), ..)) -> w
        _ -> []
      }
      let active =
        Recipient(
          order_number:,
          standing: Active(email_address:, order_cut_off:),
        )
      let awaiting_letter =
        NotificationLetter(
          id: "letter-" <> order_number <> "-" <> event_id,
          order_number:,
          kind: AwaitingPaymentLetter,
          event_id:,
          recipient: email_address,
          subject: "Order " <> order_number <> " awaiting payment",
          body: "Estimated total: "
            <> format_money(estimated_total_cents)
            <> ", maximum total: "
            <> format_money(maximum_total_cents)
            <> ", cut-off: "
            <> calendar.format_local(EuropeLondon, order_cut_off),
          recorded_at: occurred_at,
        )
      let flushed =
        list.map(waiting, fn(w) {
          compose_waiting_letter(order_number, email_address, order_cut_off, w)
        })
      #(active, [awaiting_letter, ..flushed])
    }
  }
}

fn compose_waiting_letter(
  order_number: String,
  email: String,
  order_cut_off: Timestamp,
  item: WaitingNews,
) -> NotificationLetter {
  case item {
    WaitingPaymentDeclined(event_id:, decline_reason:, occurred_at:) ->
      make_declined_letter(
        order_number,
        event_id,
        email,
        order_cut_off,
        decline_reason,
        occurred_at,
      )
    WaitingPaymentRefunded(event_id:, amount_cents:, occurred_at:) ->
      make_refunded_letter(
        order_number,
        event_id,
        email,
        amount_cents,
        occurred_at,
      )
    WaitingShipmentDispatched(
      event_id:,
      carrier_id:,
      tracking_number:,
      occurred_at:,
    ) ->
      make_dispatched_letter(
        order_number,
        event_id,
        email,
        carrier_id,
        tracking_number,
        occurred_at,
      )
    WaitingShipmentDelivered(event_id:, delivered_at:, occurred_at:) ->
      make_delivered_letter(
        order_number,
        event_id,
        email,
        delivered_at,
        occurred_at,
      )
  }
}

/// NTF-R002 Compose payment-declined letter (BR-NTF-001, BR-NTF-002, BR-NTF-003).
pub fn on_payment_declined(
  existing: Option(Recipient),
  order_number: String,
  event_id: String,
  decline_reason: String,
  occurred_at: Timestamp,
) -> #(Recipient, List(NotificationLetter)) {
  let news = WaitingPaymentDeclined(event_id:, decline_reason:, occurred_at:)
  case existing {
    None -> #(Recipient(order_number:, standing: Unknown([news])), [])
    Some(Recipient(standing: Unknown(w), ..)) -> #(
      Recipient(order_number:, standing: Unknown(list.append(w, [news]))),
      [],
    )
    Some(Recipient(standing: Active(email, cut_off), ..) as r) -> #(r, [
      make_declined_letter(
        order_number,
        event_id,
        email,
        cut_off,
        decline_reason,
        occurred_at,
      ),
    ])
    Some(Recipient(standing: OfCancelledOrder(..), ..) as r) -> #(r, [])
  }
}

/// NTF-R003 Compose order-confirmed letter (BR-NTF-003).
pub fn on_order_confirmed(
  existing: Option(Recipient),
  order_number: String,
  event_id: String,
  occurred_at: Timestamp,
) -> #(Option(Recipient), List(NotificationLetter)) {
  case existing {
    Some(Recipient(standing: Active(email, cut_off), ..) as r)
    | Some(Recipient(standing: OfCancelledOrder(email, cut_off), ..) as r) -> {
      let win = classify_window(cut_off, occurred_at)
      let letter =
        NotificationLetter(
          id: "letter-" <> order_number <> "-" <> event_id,
          order_number:,
          kind: ConfirmedLetter,
          event_id:,
          recipient: email,
          subject: "Order " <> order_number <> " confirmed",
          body: "Cancellation window is " <> window_phrase(win),
          recorded_at: occurred_at,
        )
      #(Some(r), [letter])
    }
    other -> #(other, [])
  }
}

/// NTF-R004 Record cancellation and compose cancelled letter (BR-NTF-002).
pub fn on_order_cancelled(
  existing: Option(Recipient),
  order_number: String,
  event_id: String,
  cancellation_reason: String,
  occurred_at: Timestamp,
) -> #(Option(Recipient), List(NotificationLetter)) {
  case existing {
    Some(Recipient(standing: Active(email, cut_off), ..)) -> {
      let updated =
        Recipient(
          order_number:,
          standing: OfCancelledOrder(
            email_address: email,
            order_cut_off: cut_off,
          ),
        )
      let letter =
        NotificationLetter(
          id: "letter-" <> order_number <> "-" <> event_id,
          order_number:,
          kind: CancelledLetter,
          event_id:,
          recipient: email,
          subject: "Order " <> order_number <> " cancelled",
          body: "Reason: " <> cancellation_reason <> "; customer charge: 0.00",
          recorded_at: occurred_at,
        )
      #(Some(updated), [letter])
    }
    other -> #(other, [])
  }
}

/// NTF-R005 Compose order-total-finalized letter with picked quantities and zero-picked lines.
pub fn on_order_total_finalized(
  existing: Option(Recipient),
  order_number: String,
  event_id: String,
  lines: List(FinalizedLineSummary),
  final_total_cents: Int,
  occurred_at: Timestamp,
) -> #(Option(Recipient), List(NotificationLetter)) {
  case existing {
    Some(Recipient(standing: Active(email, _), ..) as r)
    | Some(Recipient(standing: OfCancelledOrder(email, _), ..) as r) -> {
      let lines_text =
        lines
        |> list.map(format_finalized_line)
        |> string.join(", ")
      let body = case lines {
        [] -> "Final total: " <> format_money(final_total_cents)
        _ ->
          "Final total: "
          <> format_money(final_total_cents)
          <> "; lines: "
          <> lines_text
      }
      let letter =
        NotificationLetter(
          id: "letter-" <> order_number <> "-" <> event_id,
          order_number:,
          kind: TotalFinalizedLetter,
          event_id:,
          recipient: email,
          subject: "Order " <> order_number <> " final total",
          body:,
          recorded_at: occurred_at,
        )
      #(Some(r), [letter])
    }
    other -> #(other, [])
  }
}

fn format_finalized_line(line: FinalizedLineSummary) -> String {
  let #(qty_str, is_zero) = case line.picked_quantity {
    PickedGrams(g) -> #(int.to_string(g) <> " g", g == 0)
    PickedPieces(1) -> #("1 piece", False)
    PickedPieces(p) -> #(int.to_string(p) <> " pieces", p == 0)
  }
  let zero_note = case is_zero {
    True -> " (not supplied)"
    False -> ""
  }
  line.product_code
  <> ": "
  <> qty_str
  <> " ("
  <> format_money(line.final_amount_cents)
  <> ")"
  <> zero_note
}

/// NTF-R006 Compose shipment-dispatched letter (BR-NTF-001, BR-NTF-002).
pub fn on_shipment_dispatched(
  existing: Option(Recipient),
  order_number: String,
  event_id: String,
  carrier_id: String,
  tracking_number: String,
  occurred_at: Timestamp,
) -> #(Recipient, List(NotificationLetter)) {
  let news =
    WaitingShipmentDispatched(
      event_id:,
      carrier_id:,
      tracking_number:,
      occurred_at:,
    )
  case existing {
    None -> #(Recipient(order_number:, standing: Unknown([news])), [])
    Some(Recipient(standing: Unknown(w), ..)) -> #(
      Recipient(order_number:, standing: Unknown(list.append(w, [news]))),
      [],
    )
    Some(Recipient(standing: Active(email, _), ..) as r) -> #(r, [
      make_dispatched_letter(
        order_number,
        event_id,
        email,
        carrier_id,
        tracking_number,
        occurred_at,
      ),
    ])
    Some(Recipient(standing: OfCancelledOrder(..), ..) as r) -> #(r, [])
  }
}

/// NTF-R007 Compose shipment-delivered letter (BR-NTF-001, BR-NTF-002).
pub fn on_shipment_delivered(
  existing: Option(Recipient),
  order_number: String,
  event_id: String,
  delivered_at: Timestamp,
  occurred_at: Timestamp,
) -> #(Recipient, List(NotificationLetter)) {
  let news = WaitingShipmentDelivered(event_id:, delivered_at:, occurred_at:)
  case existing {
    None -> #(Recipient(order_number:, standing: Unknown([news])), [])
    Some(Recipient(standing: Unknown(w), ..)) -> #(
      Recipient(order_number:, standing: Unknown(list.append(w, [news]))),
      [],
    )
    Some(Recipient(standing: Active(email, _), ..) as r) -> #(r, [
      make_delivered_letter(
        order_number,
        event_id,
        email,
        delivered_at,
        occurred_at,
      ),
    ])
    Some(Recipient(standing: OfCancelledOrder(..), ..) as r) -> #(r, [])
  }
}

/// NTF-R008 Compose order-undelivered letter.
pub fn on_order_undelivered(
  existing: Option(Recipient),
  order_number: String,
  event_id: String,
  failure_reason: String,
  refund_amount_cents: Int,
  occurred_at: Timestamp,
) -> #(Option(Recipient), List(NotificationLetter)) {
  case existing {
    Some(Recipient(standing: Active(email, _), ..) as r)
    | Some(Recipient(standing: OfCancelledOrder(email, _), ..) as r) -> {
      let letter =
        NotificationLetter(
          id: "letter-" <> order_number <> "-" <> event_id,
          order_number:,
          kind: UndeliveredLetter,
          event_id:,
          recipient: email,
          subject: "Order " <> order_number <> " undelivered",
          body: "Reason: "
            <> failure_reason
            <> "; refund entitlement: "
            <> format_money(refund_amount_cents),
          recorded_at: occurred_at,
        )
      #(Some(r), [letter])
    }
    other -> #(other, [])
  }
}

/// NTF-R009 Compose payment-refunded letter (BR-NTF-001, BR-NTF-002: NEVER suppressed on cancelled orders).
pub fn on_payment_refunded(
  existing: Option(Recipient),
  order_number: String,
  event_id: String,
  amount_cents: Int,
  occurred_at: Timestamp,
) -> #(Recipient, List(NotificationLetter)) {
  let news = WaitingPaymentRefunded(event_id:, amount_cents:, occurred_at:)
  case existing {
    None -> #(Recipient(order_number:, standing: Unknown([news])), [])
    Some(Recipient(standing: Unknown(w), ..)) -> #(
      Recipient(order_number:, standing: Unknown(list.append(w, [news]))),
      [],
    )
    Some(Recipient(standing: Active(email, _), ..) as r)
    | Some(Recipient(standing: OfCancelledOrder(email, _), ..) as r) -> #(r, [
      make_refunded_letter(
        order_number,
        event_id,
        email,
        amount_cents,
        occurred_at,
      ),
    ])
  }
}

fn make_declined_letter(
  order_number: String,
  event_id: String,
  email: String,
  order_cut_off: Timestamp,
  decline_reason: String,
  occurred_at: Timestamp,
) -> NotificationLetter {
  let win = classify_window(order_cut_off, occurred_at)
  NotificationLetter(
    id: "letter-" <> order_number <> "-" <> event_id,
    order_number:,
    kind: AttemptDeclinedLetter,
    event_id:,
    recipient: email,
    subject: "Order " <> order_number <> " payment declined",
    body: "Decline reason: "
      <> decline_reason
      <> "; payment window is "
      <> window_phrase(win),
    recorded_at: occurred_at,
  )
}

fn make_dispatched_letter(
  order_number: String,
  event_id: String,
  email: String,
  carrier_id: String,
  tracking_number: String,
  occurred_at: Timestamp,
) -> NotificationLetter {
  NotificationLetter(
    id: "letter-" <> order_number <> "-" <> event_id,
    order_number:,
    kind: DispatchedLetter,
    event_id:,
    recipient: email,
    subject: "Order " <> order_number <> " dispatched",
    body: "Carrier: " <> carrier_id <> "; tracking: " <> tracking_number,
    recorded_at: occurred_at,
  )
}

fn make_delivered_letter(
  order_number: String,
  event_id: String,
  email: String,
  delivered_at: Timestamp,
  occurred_at: Timestamp,
) -> NotificationLetter {
  NotificationLetter(
    id: "letter-" <> order_number <> "-" <> event_id,
    order_number:,
    kind: DeliveredLetter,
    event_id:,
    recipient: email,
    subject: "Order " <> order_number <> " delivered",
    body: "Delivered at " <> calendar.format_local(EuropeLondon, delivered_at),
    recorded_at: occurred_at,
  )
}

fn make_refunded_letter(
  order_number: String,
  event_id: String,
  email: String,
  amount_cents: Int,
  occurred_at: Timestamp,
) -> NotificationLetter {
  NotificationLetter(
    id: "letter-" <> order_number <> "-" <> event_id,
    order_number:,
    kind: RefundedLetter,
    event_id:,
    recipient: email,
    subject: "Order " <> order_number <> " refunded",
    body: "Refunded amount: " <> format_money(amount_cents),
    recorded_at: occurred_at,
  )
}

fn format_money(cents: Int) -> String {
  let whole = cents / 100
  let frac = cents % 100
  let frac_str = case frac < 10 {
    True -> "0" <> int.to_string(frac)
    False -> int.to_string(frac)
  }
  int.to_string(whole) <> "." <> frac_str
}

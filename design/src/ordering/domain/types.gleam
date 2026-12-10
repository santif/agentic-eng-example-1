//// Ordering core domain types and value-level invariants.
//// @implements BR-ORD-001, BR-ORD-005, BR-ORD-006, BR-ORD-022, BR-ORD-023, BR-ORD-024, BR-ORD-026

import gleam/option.{type Option}
import textkit/visibility
import timekit/timestamp.{type Timestamp}

pub type SellingMethod {
  Weighed
  Unit
}

pub type OfferStatus {
  OnOffer
  Withdrawn
}

pub type Product {
  Product(
    code: String,
    name: String,
    selling_method: SellingMethod,
    price_cents: Int,
    offer_status: OfferStatus,
  )
}

pub type RequestedQuantity {
  RequestedGrams(Int)
  RequestedPieces(Int)
}

pub type PickedQuantity {
  PickedGrams(Int)
  PickedPieces(Int)
}

pub type DeliveryAddress {
  DeliveryAddress(
    recipient_name: String,
    street_and_number: String,
    city: String,
    postcode: String,
  )
}

pub type CancellationReason {
  CustomerRequest
  PaymentLapsed
  ShipmentUnfulfillable
}

pub type FailureReason {
  RecipientAbsent
  ParcelDamaged
  ParcelLost
}

pub type RefundReason {
  Damaged
  PoorQuality
  WrongProduct
}

pub type RefundCause {
  DeliveryRefund
  LineRefund(product_code: String, reason: RefundReason)
}

pub type RefundStage {
  RefundGranted
  RefundPaid(paid_at: Timestamp)
}

pub type RefundRecord {
  RefundRecord(
    reference: String,
    amount_cents: Int,
    cause: RefundCause,
    granted_at: Timestamp,
    stage: RefundStage,
  )
}

pub type PaymentDisplayStatus {
  PaymentOpen
  PaymentAuthorized
  PaymentCaptured
  PaymentVoided
  PaymentClosedAtZero
}

pub type PaymentFacts {
  PaymentFacts(
    status: PaymentDisplayStatus,
    latest_decline_reason: Option(String),
    authorized_cents: Option(Int),
    captured_cents: Option(Int),
    released_cents: Option(Int),
  )
}

pub type HistoryEntry {
  HistoryEntry(event: String, occurred_at: Timestamp)
}

/// Returns True iff the value contains at least one visible character: neither Unicode
/// `White_Space` nor a Unicode control character (BR-ORD-022, BR-ORD-023).
pub fn has_visible_chars(value: String) -> Bool {
  visibility.has_visible(value)
}

pub fn parse_selling_method(raw: String) -> Result(SellingMethod, Nil) {
  case raw {
    "weighed" -> Ok(Weighed)
    "unit" -> Ok(Unit)
    _ -> Error(Nil)
  }
}

pub fn selling_method_to_string(method: SellingMethod) -> String {
  case method {
    Weighed -> "weighed"
    Unit -> "unit"
  }
}

pub fn parse_offer_status(raw: String) -> Result(OfferStatus, Nil) {
  case raw {
    "on-offer" -> Ok(OnOffer)
    "withdrawn" -> Ok(Withdrawn)
    _ -> Error(Nil)
  }
}

pub fn offer_status_to_string(status: OfferStatus) -> String {
  case status {
    OnOffer -> "on-offer"
    Withdrawn -> "withdrawn"
  }
}

pub fn parse_refund_reason(raw: String) -> Result(RefundReason, Nil) {
  case raw {
    "damaged" -> Ok(Damaged)
    "poor-quality" -> Ok(PoorQuality)
    "wrong-product" -> Ok(WrongProduct)
    _ -> Error(Nil)
  }
}

pub fn refund_reason_to_string(reason: RefundReason) -> String {
  case reason {
    Damaged -> "damaged"
    PoorQuality -> "poor-quality"
    WrongProduct -> "wrong-product"
  }
}

pub fn cancellation_reason_to_string(reason: CancellationReason) -> String {
  case reason {
    CustomerRequest -> "customer-request"
    PaymentLapsed -> "payment-lapsed"
    ShipmentUnfulfillable -> "shipment-unfulfillable"
  }
}

pub fn failure_reason_to_string(reason: FailureReason) -> String {
  case reason {
    RecipientAbsent -> "recipient-absent"
    ParcelDamaged -> "parcel-damaged"
    ParcelLost -> "parcel-lost"
  }
}

pub fn parse_failure_reason(raw: String) -> Result(FailureReason, Nil) {
  case raw {
    "recipient-absent" -> Ok(RecipientAbsent)
    "parcel-damaged" -> Ok(ParcelDamaged)
    "parcel-lost" -> Ok(ParcelLost)
    _ -> Error(Nil)
  }
}

/// Validates BR-ORD-005: 50 g ..= 10,000 g in 50 g increments.
pub fn is_valid_requested_weight(grams: Int) -> Bool {
  grams >= 50 && grams <= 10_000 && grams % 50 == 0
}

/// Validates BR-ORD-006: 1 ..= 50 pieces.
pub fn is_valid_requested_pieces(pieces: Int) -> Bool {
  pieces >= 1 && pieces <= 50
}

/// Validates BR-ORD-022: all four delivery address fields contain visible characters.
pub fn blank_address_fields(addr: DeliveryAddress) -> List(String) {
  let checks = [
    #("recipient_name", addr.recipient_name),
    #("street_and_number", addr.street_and_number),
    #("city", addr.city),
    #("postcode", addr.postcode),
  ]
  collect_blank(checks, [])
}

fn collect_blank(
  items: List(#(String, String)),
  acc: List(String),
) -> List(String) {
  case items {
    [] -> reverse(acc, [])
    [#(field, value), ..rest] ->
      case has_visible_chars(value) {
        True -> collect_blank(rest, acc)
        False -> collect_blank(rest, [field, ..acc])
      }
  }
}

fn reverse(xs: List(a), acc: List(a)) -> List(a) {
  case xs {
    [] -> acc
    [h, ..t] -> reverse(t, [h, ..acc])
  }
}

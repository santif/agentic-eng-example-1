//! Ordering core domain types and value-level invariants.
//! @implements BR-ORD-001, BR-ORD-005, BR-ORD-006, BR-ORD-022, BR-ORD-023, BR-ORD-024, BR-ORD-026

use chrono::{DateTime, Utc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SellingMethod {
    Weighed,
    Unit,
}

impl SellingMethod {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "weighed" => Some(Self::Weighed),
            "unit" => Some(Self::Unit),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Weighed => "weighed",
            Self::Unit => "unit",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferStatus {
    OnOffer,
    Withdrawn,
}

impl OfferStatus {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "on-offer" => Some(Self::OnOffer),
            "withdrawn" => Some(Self::Withdrawn),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::OnOffer => "on-offer",
            Self::Withdrawn => "withdrawn",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Product {
    pub code: String,
    pub version: i32,
    pub name: String,
    pub selling_method: SellingMethod,
    pub price_cents: i64,
    pub offer_status: OfferStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestedQuantity {
    Grams(i32),
    Pieces(i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickedQuantity {
    Grams(i64),
    Pieces(i64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryAddress {
    pub recipient_name: String,
    pub street_and_number: String,
    pub city: String,
    pub postcode: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancellationReason {
    CustomerRequest,
    PaymentLapsed,
    ShipmentUnfulfillable,
}

impl CancellationReason {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "customer-request" => Some(Self::CustomerRequest),
            "payment-lapsed" => Some(Self::PaymentLapsed),
            "shipment-unfulfillable" => Some(Self::ShipmentUnfulfillable),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::CustomerRequest => "customer-request",
            Self::PaymentLapsed => "payment-lapsed",
            Self::ShipmentUnfulfillable => "shipment-unfulfillable",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureReason {
    RecipientAbsent,
    ParcelDamaged,
    ParcelLost,
}

impl FailureReason {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "recipient-absent" => Some(Self::RecipientAbsent),
            "parcel-damaged" => Some(Self::ParcelDamaged),
            "parcel-lost" => Some(Self::ParcelLost),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::RecipientAbsent => "recipient-absent",
            Self::ParcelDamaged => "parcel-damaged",
            Self::ParcelLost => "parcel-lost",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefundReason {
    Damaged,
    PoorQuality,
    WrongProduct,
}

impl RefundReason {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "damaged" => Some(Self::Damaged),
            "poor-quality" => Some(Self::PoorQuality),
            "wrong-product" => Some(Self::WrongProduct),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Damaged => "damaged",
            Self::PoorQuality => "poor-quality",
            Self::WrongProduct => "wrong-product",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefundCause {
    DeliveryRefund,
    LineRefund {
        product_code: String,
        reason: RefundReason,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefundStage {
    Granted,
    Paid(DateTime<Utc>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefundRecord {
    pub reference: String,
    pub amount_cents: i64,
    pub cause: RefundCause,
    pub granted_at: DateTime<Utc>,
    pub stage: RefundStage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentDisplayStatus {
    Open,
    Authorized,
    Captured,
    Voided,
    ClosedAtZero,
}

impl PaymentDisplayStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Authorized => "authorized",
            Self::Captured => "captured",
            Self::Voided => "voided",
            Self::ClosedAtZero => "closed-at-zero",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentFacts {
    pub status: PaymentDisplayStatus,
    pub latest_decline_reason: Option<String>,
    pub authorized_cents: Option<i64>,
    pub captured_cents: Option<i64>,
    pub released_cents: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub event: String,
    pub occurred_at: DateTime<Utc>,
}

/// Returns true iff the value contains at least one visible character: neither Unicode
/// `White_Space` nor a Unicode control character (BR-ORD-022, BR-ORD-023).
pub fn has_visible_chars(value: &str) -> bool {
    value.chars().any(|c| !c.is_whitespace() && !c.is_control())
}

/// Validates BR-ORD-005: `50 g ..= 10,000 g` in `50 g` increments.
pub fn is_valid_requested_weight(grams: i32) -> bool {
    (50..=10_000).contains(&grams) && grams % 50 == 0
}

/// Validates BR-ORD-006: `1 ..= 50` pieces.
pub fn is_valid_requested_pieces(pieces: i32) -> bool {
    (1..=50).contains(&pieces)
}

/// Validates BR-ORD-022: all four address fields must contain visible characters.
pub fn blank_address_fields(addr: &DeliveryAddress) -> Vec<&'static str> {
    let mut blank = Vec::new();
    if !has_visible_chars(&addr.recipient_name) {
        blank.push("recipient_name");
    }
    if !has_visible_chars(&addr.street_and_number) {
        blank.push("street_and_number");
    }
    if !has_visible_chars(&addr.city) {
        blank.push("city");
    }
    if !has_visible_chars(&addr.postcode) {
        blank.push("postcode");
    }
    blank
}

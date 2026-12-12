//! Pure paginated read-query specification, cursor codec, carrier visibility, and slice evaluation
//! for Shipping (`UC-017`).
//! @implements UC-017, BR-GEN-003, BR-GEN-004, BR-SHP-016, BR-SHP-017

use std::cmp::Ordering as CmpOrdering;

use chrono::{DateTime, Datelike, NaiveDate, Utc};

use crate::shipment::{DeliveryAddress, FailureReason, Shipment, ShipmentStage};

pub const DEFAULT_PAGE_SIZE: usize = 20;
pub const MIN_PAGE_SIZE: usize = 1;
pub const MAX_PAGE_SIZE: usize = 100;

/// Validated page size within `1..=100`, defaulting to `20` when omitted (`BR-GEN-003`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageSize(usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageLimitOutOfBounds;

impl PageSize {
    pub fn parse_optional(raw: Option<&str>) -> Result<Self, PageLimitOutOfBounds> {
        match raw {
            None => Ok(Self(DEFAULT_PAGE_SIZE)),
            Some(s) => {
                let parsed = s.parse::<i64>().map_err(|_| PageLimitOutOfBounds)?;
                Self::from_i64(parsed)
            }
        }
    }

    pub fn from_i64(value: i64) -> Result<Self, PageLimitOutOfBounds> {
        if !(MIN_PAGE_SIZE as i64..=MAX_PAGE_SIZE as i64).contains(&value) {
            return Err(PageLimitOutOfBounds);
        }
        Ok(Self(value as usize))
    }

    pub fn get(self) -> usize {
        self.0
    }
}

/// Generic cursor-paginated slice result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageResult<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
}

/// Closed 4-stage carrier-visible filter set (`BR-SHP-017`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarrierShipmentStageFilter {
    Picked,
    Dispatched,
    Delivered,
    DeliveryFailed,
}

impl CarrierShipmentStageFilter {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "picked" => Some(Self::Picked),
            "dispatched" => Some(Self::Dispatched),
            "delivered" => Some(Self::Delivered),
            "delivery-failed" => Some(Self::DeliveryFailed),
            _ => None,
        }
    }

    pub fn from_stage(stage: &ShipmentStage) -> Option<Self> {
        match stage {
            ShipmentStage::Picked { .. } => Some(Self::Picked),
            ShipmentStage::Dispatched { .. } => Some(Self::Dispatched),
            ShipmentStage::Delivered { .. } => Some(Self::Delivered),
            ShipmentStage::DeliveryFailed { .. } => Some(Self::DeliveryFailed),
            ShipmentStage::AwaitingPicking
            | ShipmentStage::Unfulfillable { .. }
            | ShipmentStage::Cancelled { .. } => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Picked => "picked",
            Self::Dispatched => "dispatched",
            Self::Delivered => "delivered",
            Self::DeliveryFailed => "delivery-failed",
        }
    }
}

/// Evaluates whether a stored shipment is visible to `requesting_carrier_id` (`BR-SHP-016`):
/// - `picked` shipments are visible to every carrier for collection;
/// - `dispatched`, `delivered`, and `delivery-failed` shipments are visible exclusively to their
///   recorded dispatching carrier;
/// - `awaiting-picking`, `unfulfillable`, and `cancelled` shipments are never visible.
pub fn is_carrier_visible(shipment: &Shipment, requesting_carrier_id: &str) -> bool {
    match &shipment.stage {
        ShipmentStage::Picked { .. } => true,
        ShipmentStage::Dispatched { carrier_id, .. }
        | ShipmentStage::Delivered { carrier_id, .. }
        | ShipmentStage::DeliveryFailed { carrier_id, .. } => carrier_id == requesting_carrier_id,
        ShipmentStage::AwaitingPicking
        | ShipmentStage::Unfulfillable { .. }
        | ShipmentStage::Cancelled { .. } => false,
    }
}

/// Closed carrier shipment sort orders (`BR-SHP-017`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarrierShipmentSort {
    DeliveryDateAsc,
    OrderNumberAsc,
}

impl CarrierShipmentSort {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "delivery_date_asc" => Some(Self::DeliveryDateAsc),
            "order_number_asc" => Some(Self::OrderNumberAsc),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::DeliveryDateAsc => "delivery_date_asc",
            Self::OrderNumberAsc => "order_number_asc",
        }
    }

    pub fn compare_shipments(self, a: &Shipment, b: &Shipment) -> CmpOrdering {
        match self {
            Self::DeliveryDateAsc => a
                .delivery_date
                .cmp(&b.delivery_date)
                .then_with(|| a.order_cut_off.cmp(&b.order_cut_off))
                .then_with(|| a.order_number.cmp(&b.order_number)),
            Self::OrderNumberAsc => a.order_number.cmp(&b.order_number),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CarrierShipmentCursorBoundary {
    DeliveryDateAsc {
        delivery_date: NaiveDate,
        order_cut_off: DateTime<Utc>,
        order_number: String,
    },
    OrderNumberAsc {
        order_number: String,
    },
}

impl CarrierShipmentCursorBoundary {
    pub fn is_strictly_before(&self, shipment: &Shipment) -> bool {
        match self {
            Self::DeliveryDateAsc {
                delivery_date,
                order_cut_off,
                order_number,
            } => {
                (
                    shipment.delivery_date,
                    shipment.order_cut_off,
                    shipment.order_number.as_str(),
                ) > (*delivery_date, *order_cut_off, order_number.as_str())
            }
            Self::OrderNumberAsc { order_number } => {
                shipment.order_number.as_str() > order_number.as_str()
            }
        }
    }

    fn from_raw_parts(
        sort: CarrierShipmentSort,
        sort_val_1: &str,
        sort_val_2: &str,
        order_number: &str,
    ) -> Option<Self> {
        if order_number.is_empty() {
            return None;
        }
        match sort {
            CarrierShipmentSort::DeliveryDateAsc => {
                let delivery_date = parse_strict_iso_date(sort_val_1)?;
                let cutoff_micros = sort_val_2.parse::<i64>().ok()?;
                let order_cut_off = DateTime::from_timestamp_micros(cutoff_micros)
                    .filter(|dt| (1..=9999).contains(&dt.year()))?;
                Some(Self::DeliveryDateAsc {
                    delivery_date,
                    order_cut_off,
                    order_number: order_number.to_owned(),
                })
            }
            CarrierShipmentSort::OrderNumberAsc => {
                if sort_val_1 != order_number || !sort_val_2.is_empty() {
                    return None;
                }
                Some(Self::OrderNumberAsc {
                    order_number: order_number.to_owned(),
                })
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarrierShipmentsRefusal {
    PageLimitOutOfBounds,
    ShipmentStageUnknown,
    DeliveryDateInvalid,
    SortOrderUnknown,
    CursorInvalid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarrierShipmentsQuery {
    pub carrier_id: String,
    pub search: Option<String>,
    pub stage: Option<CarrierShipmentStageFilter>,
    pub delivery_date: Option<NaiveDate>,
    pub sort: CarrierShipmentSort,
    pub limit: PageSize,
    pub after: Option<CarrierShipmentCursorBoundary>,
}

impl CarrierShipmentsQuery {
    pub fn validate(
        carrier_id: &str,
        q: Option<&str>,
        stage_raw: Option<&str>,
        delivery_date_raw: Option<&str>,
        sort_raw: Option<&str>,
        limit_raw: Option<&str>,
        cursor_raw: Option<&str>,
    ) -> Result<Self, CarrierShipmentsRefusal> {
        let limit = PageSize::parse_optional(limit_raw)
            .map_err(|_| CarrierShipmentsRefusal::PageLimitOutOfBounds)?;
        let stage = match stage_raw {
            None => None,
            Some(raw) => Some(
                CarrierShipmentStageFilter::parse(raw)
                    .ok_or(CarrierShipmentsRefusal::ShipmentStageUnknown)?,
            ),
        };
        let delivery_date = match delivery_date_raw {
            None => None,
            Some(raw) => Some(
                parse_strict_iso_date(raw).ok_or(CarrierShipmentsRefusal::DeliveryDateInvalid)?,
            ),
        };
        let sort = match sort_raw {
            None => CarrierShipmentSort::DeliveryDateAsc,
            Some(raw) => {
                CarrierShipmentSort::parse(raw).ok_or(CarrierShipmentsRefusal::SortOrderUnknown)?
            }
        };
        let search = normalize_search_text(q);

        let after = match cursor_raw {
            None => None,
            Some(token) => {
                let fields =
                    decode_cursor_fields(token).ok_or(CarrierShipmentsRefusal::CursorInvalid)?;
                if fields.len() != 9 {
                    return Err(CarrierShipmentsRefusal::CursorInvalid);
                }
                let expected_q = search.as_deref().unwrap_or("");
                let expected_stage = stage.map(CarrierShipmentStageFilter::as_str).unwrap_or("");
                let expected_date = delivery_date
                    .map(|d| d.format("%Y-%m-%d").to_string())
                    .unwrap_or_default();
                if fields[0] != "uc017"
                    || fields[1] != carrier_id
                    || fields[2] != expected_q
                    || fields[3] != expected_stage
                    || fields[4] != expected_date
                    || fields[5] != sort.as_str()
                {
                    return Err(CarrierShipmentsRefusal::CursorInvalid);
                }
                Some(
                    CarrierShipmentCursorBoundary::from_raw_parts(
                        sort, &fields[6], &fields[7], &fields[8],
                    )
                    .ok_or(CarrierShipmentsRefusal::CursorInvalid)?,
                )
            }
        };

        Ok(Self {
            carrier_id: carrier_id.to_owned(),
            search,
            stage,
            delivery_date,
            sort,
            limit,
            after,
        })
    }

    pub fn encode_cursor(
        &self,
        last_order_number: &str,
        last_delivery_date: NaiveDate,
        last_order_cut_off: DateTime<Utc>,
    ) -> String {
        let q_str = self.search.as_deref().unwrap_or("");
        let stage_str = self
            .stage
            .map(CarrierShipmentStageFilter::as_str)
            .unwrap_or("");
        let date_filter_str = self
            .delivery_date
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_default();
        let (s1, s2) = match self.sort {
            CarrierShipmentSort::DeliveryDateAsc => (
                last_delivery_date.format("%Y-%m-%d").to_string(),
                last_order_cut_off.timestamp_micros().to_string(),
            ),
            CarrierShipmentSort::OrderNumberAsc => (last_order_number.to_owned(), String::new()),
        };
        encode_cursor_fields(&[
            "uc017",
            &self.carrier_id,
            q_str,
            stage_str,
            &date_filter_str,
            self.sort.as_str(),
            &s1,
            &s2,
            last_order_number,
        ])
    }
}

/// Carrier shipment list entry projected for `UC-017`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarrierShipmentSummary {
    pub order_number: String,
    pub shipment_stage: CarrierShipmentStageFilter,
    pub delivery_date: NaiveDate,
    pub order_cut_off: DateTime<Utc>,
    pub delivery_address: DeliveryAddress,
    pub delivery_note: Option<String>,
    pub line_count: usize,
    pub carrier_id: Option<String>,
    pub tracking_number: Option<String>,
    pub handed_over_at: Option<DateTime<Utc>>,
    pub delivered_at: Option<DateTime<Utc>>,
    pub failure_reason: Option<FailureReason>,
}

impl CarrierShipmentSummary {
    pub fn try_project(shipment: &Shipment) -> Option<Self> {
        let shipment_stage = CarrierShipmentStageFilter::from_stage(&shipment.stage)?;
        let (carrier_id, tracking_number, handed_over_at, delivered_at, failure_reason) =
            match &shipment.stage {
                ShipmentStage::Picked { .. } => (None, None, None, None, None),
                ShipmentStage::Dispatched {
                    carrier_id,
                    tracking_number,
                    handed_over_at,
                    ..
                } => (
                    Some(carrier_id.clone()),
                    Some(tracking_number.clone()),
                    Some(*handed_over_at),
                    None,
                    None,
                ),
                ShipmentStage::Delivered {
                    carrier_id,
                    tracking_number,
                    handed_over_at,
                    delivered_at,
                    ..
                } => (
                    Some(carrier_id.clone()),
                    Some(tracking_number.clone()),
                    Some(*handed_over_at),
                    Some(*delivered_at),
                    None,
                ),
                ShipmentStage::DeliveryFailed {
                    carrier_id,
                    tracking_number,
                    handed_over_at,
                    failure_reason,
                    ..
                } => (
                    Some(carrier_id.clone()),
                    Some(tracking_number.clone()),
                    Some(*handed_over_at),
                    None,
                    Some(*failure_reason),
                ),
                ShipmentStage::AwaitingPicking
                | ShipmentStage::Unfulfillable { .. }
                | ShipmentStage::Cancelled { .. } => return None,
            };

        Some(Self {
            order_number: shipment.order_number.clone(),
            shipment_stage,
            delivery_date: shipment.delivery_date,
            order_cut_off: shipment.order_cut_off,
            delivery_address: shipment.delivery_address.clone(),
            delivery_note: shipment.delivery_note.clone(),
            line_count: shipment.lines.len(),
            carrier_id,
            tracking_number,
            handed_over_at,
            delivered_at,
            failure_reason,
        })
    }
}

/// Pure domain execution of `UC-017` (`BR-SHP-016`, `BR-SHP-017`, `BR-GEN-003`, `BR-GEN-004`).
pub fn list_carrier_shipments(
    shipments: &[Shipment],
    query: &CarrierShipmentsQuery,
) -> PageResult<CarrierShipmentSummary> {
    let mut matched: Vec<&Shipment> = shipments
        .iter()
        .filter(|s| is_carrier_visible(s, &query.carrier_id))
        .filter(|s| {
            query
                .stage
                .is_none_or(|st| CarrierShipmentStageFilter::from_stage(&s.stage) == Some(st))
        })
        .filter(|s| query.delivery_date.is_none_or(|d| s.delivery_date == d))
        .filter(|s| matches_shipment_search(s, query.search.as_deref()))
        .collect();

    matched.sort_by(|a, b| query.sort.compare_shipments(a, b));

    let post_cursor: Vec<&Shipment> = match &query.after {
        None => matched,
        Some(boundary) => matched
            .into_iter()
            .filter(|s| boundary.is_strictly_before(s))
            .collect(),
    };

    let page_len = query.limit.get();
    let has_more = post_cursor.len() > page_len;
    let slice = &post_cursor[..post_cursor.len().min(page_len)];
    let next_cursor = if has_more {
        slice.last().map(|last| {
            query.encode_cursor(&last.order_number, last.delivery_date, last.order_cut_off)
        })
    } else {
        None
    };

    PageResult {
        items: slice
            .iter()
            .filter_map(|s| CarrierShipmentSummary::try_project(s))
            .collect(),
        next_cursor,
    }
}

fn shipment_tracking_number(shipment: &Shipment) -> Option<&str> {
    match &shipment.stage {
        ShipmentStage::Dispatched {
            tracking_number, ..
        }
        | ShipmentStage::Delivered {
            tracking_number, ..
        }
        | ShipmentStage::DeliveryFailed {
            tracking_number, ..
        } => Some(tracking_number.as_str()),
        _ => None,
    }
}

fn matches_shipment_search(shipment: &Shipment, normalized_search: Option<&str>) -> bool {
    let Some(needle) = normalized_search else {
        return true;
    };
    if shipment.order_number.to_lowercase().contains(needle) {
        return true;
    }
    if shipment
        .delivery_address
        .postcode
        .to_lowercase()
        .contains(needle)
    {
        return true;
    }
    shipment_tracking_number(shipment).is_some_and(|trk| trk.to_lowercase().contains(needle))
}

pub fn normalize_search_text(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_lowercase())
    }
}

pub fn parse_strict_iso_date(raw: &str) -> Option<NaiveDate> {
    if raw.len() != 10 {
        return None;
    }
    let bytes = raw.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    if !bytes
        .iter()
        .enumerate()
        .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
    {
        return None;
    }
    NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .ok()
        .filter(|d| (1..=9999).contains(&d.year()))
}

pub fn encode_cursor_fields(fields: &[&str]) -> String {
    let mut raw = String::from("c1;");
    for f in fields {
        raw.push_str(&f.len().to_string());
        raw.push(':');
        raw.push_str(f);
        raw.push(';');
    }
    base64url_encode_nopad(raw.as_bytes())
}

pub fn decode_cursor_fields(token: &str) -> Option<Vec<String>> {
    if token.is_empty() {
        return None;
    }
    let bytes = base64url_decode_nopad(token)?;
    let text = String::from_utf8(bytes).ok()?;
    if text.contains('\0') {
        return None;
    }
    let mut rest = text.strip_prefix("c1;")?;
    let mut fields = Vec::new();
    while !rest.is_empty() {
        let (len_str, after_colon) = rest.split_once(':')?;
        if len_str.is_empty() || (len_str.len() > 1 && len_str.starts_with('0')) {
            return None;
        }
        if !len_str.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let byte_len = len_str.parse::<usize>().ok()?;
        let end_with_sep = byte_len.checked_add(1)?;
        if after_colon.len() < end_with_sep {
            return None;
        }
        if !after_colon.is_char_boundary(byte_len) {
            return None;
        }
        let val = after_colon.get(..byte_len)?;
        if after_colon.as_bytes().get(byte_len) != Some(&b';') {
            return None;
        }
        fields.push(val.to_owned());
        rest = after_colon.get(end_with_sep..)?;
    }
    if fields.is_empty() {
        return None;
    }
    Some(fields)
}

const B64URL_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn base64url_encode_nopad(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0];
        let b1 = if chunk.len() > 1 { chunk[1] } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] } else { 0 };

        out.push(B64URL_ALPHABET[(b0 >> 2) as usize] as char);
        out.push(B64URL_ALPHABET[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64URL_ALPHABET[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(B64URL_ALPHABET[(b2 & 0x3f) as usize] as char);
        }
    }
    out
}

fn b64url_val(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'-' => Some(62),
        b'_' => Some(63),
        _ => None,
    }
}

fn base64url_decode_nopad(token: &str) -> Option<Vec<u8>> {
    let bytes = token.as_bytes();
    if bytes.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    let mut i = 0;
    while i + 4 <= bytes.len() {
        let v0 = b64url_val(bytes[i])?;
        let v1 = b64url_val(bytes[i + 1])?;
        let v2 = b64url_val(bytes[i + 2])?;
        let v3 = b64url_val(bytes[i + 3])?;
        out.push((v0 << 2) | (v1 >> 4));
        out.push((v1 << 4) | (v2 >> 2));
        out.push((v2 << 6) | v3);
        i += 4;
    }
    match bytes.len() - i {
        0 => {}
        2 => {
            let v0 = b64url_val(bytes[i])?;
            let v1 = b64url_val(bytes[i + 1])?;
            if (v1 & 0x0f) != 0 {
                return None;
            }
            out.push((v0 << 2) | (v1 >> 4));
        }
        3 => {
            let v0 = b64url_val(bytes[i])?;
            let v1 = b64url_val(bytes[i + 1])?;
            let v2 = b64url_val(bytes[i + 2])?;
            if (v2 & 0x03) != 0 {
                return None;
            }
            out.push((v0 << 2) | (v1 >> 4));
            out.push((v1 << 4) | (v2 >> 2));
        }
        _ => return None,
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;
    use crate::shipment::{Quantity, SellingMethod, ShipmentLine};

    fn sample_shipment(
        order_number: &str,
        delivery_date: NaiveDate,
        order_cut_off: DateTime<Utc>,
        postcode: &str,
        stage: ShipmentStage,
    ) -> Shipment {
        Shipment {
            order_number: order_number.to_owned(),
            version: 1,
            delivery_date,
            order_cut_off,
            delivery_address: DeliveryAddress {
                recipient_name: "Ada Lovelace".to_owned(),
                street_and_number: "12 High St".to_owned(),
                city: "London".to_owned(),
                postcode: postcode.to_owned(),
            },
            delivery_note: None,
            lines: vec![ShipmentLine {
                product_code: "PEAR-CONF".to_owned(),
                product_name: "Conference pears".to_owned(),
                selling_method: SellingMethod::Weighed,
                requested_quantity: Quantity::Grams(1000),
                picked_quantity: Some(Quantity::Grams(1000)),
            }],
            stage,
        }
    }

    // --- BR-GEN-003 (7 rows) ---
    #[test]
    fn br_gen_003_row_1_omitted_defaults_to_20() {
        assert_eq!(PageSize::parse_optional(None).unwrap().get(), 20);
    }

    #[test]
    fn br_gen_003_row_2_minimum_1_allowed() {
        assert_eq!(PageSize::parse_optional(Some("1")).unwrap().get(), 1);
    }

    #[test]
    fn br_gen_003_row_3_standard_20_allowed() {
        assert_eq!(PageSize::parse_optional(Some("20")).unwrap().get(), 20);
    }

    #[test]
    fn br_gen_003_row_4_maximum_100_allowed() {
        assert_eq!(PageSize::parse_optional(Some("100")).unwrap().get(), 100);
    }

    #[test]
    fn br_gen_003_row_5_zero_refused() {
        assert_eq!(
            PageSize::parse_optional(Some("0")),
            Err(PageLimitOutOfBounds)
        );
    }

    #[test]
    fn br_gen_003_row_6_negative_refused() {
        assert_eq!(
            PageSize::parse_optional(Some("-5")),
            Err(PageLimitOutOfBounds)
        );
    }

    #[test]
    fn br_gen_003_row_7_above_100_refused() {
        assert_eq!(
            PageSize::parse_optional(Some("101")),
            Err(PageLimitOutOfBounds)
        );
    }

    // --- BR-GEN-004 (6 rows) ---
    #[test]
    fn br_gen_004_row_1_first_page_emits_bound_cursor_when_more_remain() {
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let shipments = vec![
            sample_shipment(
                "O-1001",
                d,
                t,
                "SW1A 1AA",
                ShipmentStage::Picked { picked_at: t },
            ),
            sample_shipment(
                "O-1002",
                d,
                t,
                "SW1A 1AA",
                ShipmentStage::Picked { picked_at: t },
            ),
            sample_shipment(
                "O-1003",
                d,
                t,
                "SW1A 1AA",
                ShipmentStage::Picked { picked_at: t },
            ),
        ];
        let q = CarrierShipmentsQuery::validate("CARR-1", None, None, None, None, Some("2"), None)
            .unwrap();
        let page1 = list_carrier_shipments(&shipments, &q);
        let nums: Vec<&str> = page1
            .items
            .iter()
            .map(|s| s.order_number.as_str())
            .collect();
        assert_eq!(nums, vec!["O-1001", "O-1002"]);
        assert!(page1.next_cursor.is_some());
    }

    #[test]
    fn br_gen_004_row_2_second_page_advances_strictly_past_boundary_with_no_next_cursor() {
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let shipments = vec![
            sample_shipment(
                "O-1001",
                d,
                t,
                "SW1A 1AA",
                ShipmentStage::Picked { picked_at: t },
            ),
            sample_shipment(
                "O-1002",
                d,
                t,
                "SW1A 1AA",
                ShipmentStage::Picked { picked_at: t },
            ),
            sample_shipment(
                "O-1003",
                d,
                t,
                "SW1A 1AA",
                ShipmentStage::Picked { picked_at: t },
            ),
        ];
        let q1 = CarrierShipmentsQuery::validate("CARR-1", None, None, None, None, Some("2"), None)
            .unwrap();
        let page1 = list_carrier_shipments(&shipments, &q1);
        let q2 = CarrierShipmentsQuery::validate(
            "CARR-1",
            None,
            None,
            None,
            None,
            Some("2"),
            page1.next_cursor.as_deref(),
        )
        .unwrap();
        let page2 = list_carrier_shipments(&shipments, &q2);
        let nums: Vec<&str> = page2
            .items
            .iter()
            .map(|s| s.order_number.as_str())
            .collect();
        assert_eq!(nums, vec!["O-1003"]);
        assert_eq!(page2.next_cursor, None);
    }

    #[test]
    fn br_gen_004_row_3_exact_page_boundary_omits_next_cursor() {
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let shipments = vec![
            sample_shipment(
                "O-1001",
                d,
                t,
                "SW1A 1AA",
                ShipmentStage::Picked { picked_at: t },
            ),
            sample_shipment(
                "O-1002",
                d,
                t,
                "SW1A 1AA",
                ShipmentStage::Picked { picked_at: t },
            ),
        ];
        let q = CarrierShipmentsQuery::validate("CARR-1", None, None, None, None, Some("2"), None)
            .unwrap();
        let page = list_carrier_shipments(&shipments, &q);
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.next_cursor, None);
    }

    #[test]
    fn br_gen_004_row_4_malformed_cursor_refused() {
        assert_eq!(
            CarrierShipmentsQuery::validate(
                "CARR-1",
                None,
                None,
                None,
                None,
                Some("2"),
                Some("%%%not-a-valid-cursor%%%")
            ),
            Err(CarrierShipmentsRefusal::CursorInvalid)
        );
    }

    #[test]
    fn br_gen_004_row_5_cursor_mismatched_with_sort_order_refused() {
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let q1 = CarrierShipmentsQuery::validate("CARR-1", None, None, None, None, Some("2"), None)
            .unwrap();
        let cursor = q1.encode_cursor("O-1002", d, t);
        assert_eq!(
            CarrierShipmentsQuery::validate(
                "CARR-1",
                None,
                None,
                None,
                Some("order_number_asc"),
                Some("2"),
                Some(&cursor)
            ),
            Err(CarrierShipmentsRefusal::CursorInvalid)
        );
    }

    #[test]
    fn br_gen_004_row_6_cursor_mismatched_with_filter_or_carrier_refused() {
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let q1 = CarrierShipmentsQuery::validate(
            "CARR-1",
            Some("sw1a"),
            None,
            None,
            None,
            Some("2"),
            None,
        )
        .unwrap();
        let cursor = q1.encode_cursor("O-1002", d, t);
        assert_eq!(
            CarrierShipmentsQuery::validate(
                "CARR-1",
                Some("ec1a"),
                None,
                None,
                None,
                Some("2"),
                Some(&cursor)
            ),
            Err(CarrierShipmentsRefusal::CursorInvalid)
        );
    }

    // --- BR-SHP-016 (10 rows) ---
    #[test]
    fn br_shp_016_row_1_awaiting_picking_excluded() {
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let s = sample_shipment("O-1001", d, t, "SW1A 1AA", ShipmentStage::AwaitingPicking);
        assert!(!is_carrier_visible(&s, "CARR-1"));
    }

    #[test]
    fn br_shp_016_row_2_picked_included_for_any_carrier() {
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let s = sample_shipment(
            "O-1001",
            d,
            t,
            "SW1A 1AA",
            ShipmentStage::Picked { picked_at: t },
        );
        assert!(is_carrier_visible(&s, "CARR-1"));
    }

    #[test]
    fn br_shp_016_row_3_unfulfillable_excluded() {
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let s = sample_shipment(
            "O-1001",
            d,
            t,
            "SW1A 1AA",
            ShipmentStage::Unfulfillable { picked_at: t },
        );
        assert!(!is_carrier_visible(&s, "CARR-1"));
    }

    #[test]
    fn br_shp_016_row_4_cancelled_excluded() {
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let s = sample_shipment(
            "O-1001",
            d,
            t,
            "SW1A 1AA",
            ShipmentStage::Cancelled {
                cancelled_at: t,
                prior_picked_at: None,
            },
        );
        assert!(!is_carrier_visible(&s, "CARR-1"));
    }

    #[test]
    fn br_shp_016_row_5_dispatched_by_same_carrier_included() {
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let s = sample_shipment(
            "O-1001",
            d,
            t,
            "SW1A 1AA",
            ShipmentStage::Dispatched {
                picked_at: t,
                carrier_id: "CARR-1".to_owned(),
                tracking_number: "TRK-1".to_owned(),
                handed_over_at: t,
                dispatch_recorded_at: t,
            },
        );
        assert!(is_carrier_visible(&s, "CARR-1"));
    }

    #[test]
    fn br_shp_016_row_6_dispatched_by_other_carrier_excluded() {
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let s = sample_shipment(
            "O-1001",
            d,
            t,
            "SW1A 1AA",
            ShipmentStage::Dispatched {
                picked_at: t,
                carrier_id: "CARR-2".to_owned(),
                tracking_number: "TRK-2".to_owned(),
                handed_over_at: t,
                dispatch_recorded_at: t,
            },
        );
        assert!(!is_carrier_visible(&s, "CARR-1"));
    }

    #[test]
    fn br_shp_016_row_7_delivered_by_same_carrier_included() {
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let s = sample_shipment(
            "O-1001",
            d,
            t,
            "SW1A 1AA",
            ShipmentStage::Delivered {
                picked_at: t,
                carrier_id: "CARR-1".to_owned(),
                tracking_number: "TRK-1".to_owned(),
                handed_over_at: t,
                dispatch_recorded_at: t,
                delivered_at: t,
            },
        );
        assert!(is_carrier_visible(&s, "CARR-1"));
    }

    #[test]
    fn br_shp_016_row_8_delivered_by_other_carrier_excluded() {
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let s = sample_shipment(
            "O-1001",
            d,
            t,
            "SW1A 1AA",
            ShipmentStage::Delivered {
                picked_at: t,
                carrier_id: "CARR-2".to_owned(),
                tracking_number: "TRK-2".to_owned(),
                handed_over_at: t,
                dispatch_recorded_at: t,
                delivered_at: t,
            },
        );
        assert!(!is_carrier_visible(&s, "CARR-1"));
    }

    #[test]
    fn br_shp_016_row_9_delivery_failed_by_same_carrier_included() {
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let s = sample_shipment(
            "O-1001",
            d,
            t,
            "SW1A 1AA",
            ShipmentStage::DeliveryFailed {
                picked_at: t,
                carrier_id: "CARR-1".to_owned(),
                tracking_number: "TRK-1".to_owned(),
                handed_over_at: t,
                dispatch_recorded_at: t,
                failure_reason: FailureReason::RecipientAbsent,
            },
        );
        assert!(is_carrier_visible(&s, "CARR-1"));
    }

    #[test]
    fn br_shp_016_row_10_delivery_failed_by_other_carrier_excluded() {
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let s = sample_shipment(
            "O-1001",
            d,
            t,
            "SW1A 1AA",
            ShipmentStage::DeliveryFailed {
                picked_at: t,
                carrier_id: "CARR-2".to_owned(),
                tracking_number: "TRK-2".to_owned(),
                handed_over_at: t,
                dispatch_recorded_at: t,
                failure_reason: FailureReason::RecipientAbsent,
            },
        );
        assert!(!is_carrier_visible(&s, "CARR-1"));
    }

    // --- BR-SHP-017 (8 rows) ---
    #[test]
    fn br_shp_017_row_1_default_delivery_date_asc_breaks_ties_by_cutoff_and_order_number() {
        let t_early = Utc.with_ymd_and_hms(2026, 4, 11, 18, 0, 0).unwrap();
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d12 = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let d13 = NaiveDate::from_ymd_opt(2026, 4, 13).unwrap();

        // Equal cut-off on same delivery date -> tie broken by ascending lexicographical order_number.
        let shipments = vec![
            sample_shipment(
                "O-1009",
                d12,
                t,
                "SW1A 1AA",
                ShipmentStage::Picked { picked_at: t },
            ),
            sample_shipment(
                "O-1003",
                d12,
                t,
                "SW1A 1AA",
                ShipmentStage::Picked { picked_at: t },
            ),
            sample_shipment(
                "O-1001",
                d13,
                t,
                "SW1A 1AA",
                ShipmentStage::Picked { picked_at: t },
            ),
        ];
        let q =
            CarrierShipmentsQuery::validate("CARR-1", None, None, None, None, None, None).unwrap();
        let res = list_carrier_shipments(&shipments, &q);
        let nums: Vec<&str> = res.items.iter().map(|s| s.order_number.as_str()).collect();
        assert_eq!(nums, vec!["O-1003", "O-1009", "O-1001"]);

        // Distinct cut-offs on same delivery date -> earlier cut-off wins before order_number tie-break.
        let shipments_by_cutoff = vec![
            sample_shipment(
                "O-1009",
                d12,
                t_early,
                "SW1A 1AA",
                ShipmentStage::Picked { picked_at: t },
            ),
            sample_shipment(
                "O-1003",
                d12,
                t,
                "SW1A 1AA",
                ShipmentStage::Picked { picked_at: t },
            ),
            sample_shipment(
                "O-1001",
                d13,
                t_early,
                "SW1A 1AA",
                ShipmentStage::Picked { picked_at: t },
            ),
        ];
        let res_cutoff = list_carrier_shipments(&shipments_by_cutoff, &q);
        let nums_cutoff: Vec<&str> = res_cutoff
            .items
            .iter()
            .map(|s| s.order_number.as_str())
            .collect();
        assert_eq!(nums_cutoff, vec!["O-1009", "O-1003", "O-1001"]);
    }

    #[test]
    fn br_shp_017_row_2_sort_order_number_asc() {
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d12 = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let d13 = NaiveDate::from_ymd_opt(2026, 4, 13).unwrap();
        let shipments = vec![
            sample_shipment(
                "O-1009",
                d12,
                t,
                "SW1A 1AA",
                ShipmentStage::Picked { picked_at: t },
            ),
            sample_shipment(
                "O-1003",
                d12,
                t,
                "SW1A 1AA",
                ShipmentStage::Picked { picked_at: t },
            ),
            sample_shipment(
                "O-1001",
                d13,
                t,
                "SW1A 1AA",
                ShipmentStage::Picked { picked_at: t },
            ),
        ];
        let q = CarrierShipmentsQuery::validate(
            "CARR-1",
            None,
            None,
            None,
            Some("order_number_asc"),
            None,
            None,
        )
        .unwrap();
        let res = list_carrier_shipments(&shipments, &q);
        let nums: Vec<&str> = res.items.iter().map(|s| s.order_number.as_str()).collect();
        assert_eq!(nums, vec!["O-1001", "O-1003", "O-1009"]);
    }

    #[test]
    fn br_shp_017_row_3_case_insensitive_tracking_number_search() {
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let shipments = vec![
            sample_shipment(
                "O-1003",
                d,
                t,
                "SW1A 1AA",
                ShipmentStage::Dispatched {
                    picked_at: t,
                    carrier_id: "CARR-1".to_owned(),
                    tracking_number: "TRK-100".to_owned(),
                    handed_over_at: t,
                    dispatch_recorded_at: t,
                },
            ),
            sample_shipment(
                "O-1009",
                d,
                t,
                "EC1A 1BB",
                ShipmentStage::Picked { picked_at: t },
            ),
        ];
        let q = CarrierShipmentsQuery::validate(
            "CARR-1",
            Some("trk-100"),
            None,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let res = list_carrier_shipments(&shipments, &q);
        let nums: Vec<&str> = res.items.iter().map(|s| s.order_number.as_str()).collect();
        assert_eq!(nums, vec!["O-1003"]);
    }

    #[test]
    fn br_shp_017_row_4_case_insensitive_postcode_search() {
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let shipments = vec![
            sample_shipment(
                "O-1003",
                d,
                t,
                "SW1A 1AA",
                ShipmentStage::Dispatched {
                    picked_at: t,
                    carrier_id: "CARR-1".to_owned(),
                    tracking_number: "TRK-100".to_owned(),
                    handed_over_at: t,
                    dispatch_recorded_at: t,
                },
            ),
            sample_shipment(
                "O-1009",
                d,
                t,
                "EC1A 1BB",
                ShipmentStage::Picked { picked_at: t },
            ),
        ];
        let q =
            CarrierShipmentsQuery::validate("CARR-1", Some("ec1a"), None, None, None, None, None)
                .unwrap();
        let res = list_carrier_shipments(&shipments, &q);
        let nums: Vec<&str> = res.items.iter().map(|s| s.order_number.as_str()).collect();
        assert_eq!(nums, vec!["O-1009"]);
    }

    #[test]
    fn br_shp_017_row_5_combined_stage_and_delivery_date_filter() {
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d12 = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let d13 = NaiveDate::from_ymd_opt(2026, 4, 13).unwrap();
        let shipments = vec![
            sample_shipment(
                "O-1003",
                d12,
                t,
                "SW1A 1AA",
                ShipmentStage::Dispatched {
                    picked_at: t,
                    carrier_id: "CARR-1".to_owned(),
                    tracking_number: "TRK-100".to_owned(),
                    handed_over_at: t,
                    dispatch_recorded_at: t,
                },
            ),
            sample_shipment(
                "O-1009",
                d12,
                t,
                "EC1A 1BB",
                ShipmentStage::Picked { picked_at: t },
            ),
            sample_shipment(
                "O-1010",
                d13,
                t,
                "EC1A 1BB",
                ShipmentStage::Picked { picked_at: t },
            ),
        ];
        let q = CarrierShipmentsQuery::validate(
            "CARR-1",
            None,
            Some("picked"),
            Some("2026-04-12"),
            None,
            None,
            None,
        )
        .unwrap();
        let res = list_carrier_shipments(&shipments, &q);
        let nums: Vec<&str> = res.items.iter().map(|s| s.order_number.as_str()).collect();
        assert_eq!(nums, vec!["O-1009"]);
    }

    #[test]
    fn br_shp_017_row_6_non_carrier_visible_stage_filter_refused() {
        assert_eq!(
            CarrierShipmentsQuery::validate(
                "CARR-1",
                None,
                Some("awaiting-picking"),
                None,
                None,
                None,
                None
            ),
            Err(CarrierShipmentsRefusal::ShipmentStageUnknown)
        );
    }

    #[test]
    fn br_shp_017_row_7_invalid_calendar_date_refused() {
        assert_eq!(
            CarrierShipmentsQuery::validate(
                "CARR-1",
                None,
                None,
                Some("2026-02-30"),
                None,
                None,
                None
            ),
            Err(CarrierShipmentsRefusal::DeliveryDateInvalid)
        );
    }

    #[test]
    fn br_shp_017_row_8_unknown_sort_order_refused() {
        assert_eq!(
            CarrierShipmentsQuery::validate("CARR-1", None, None, None, Some("latest"), None, None),
            Err(CarrierShipmentsRefusal::SortOrderUnknown)
        );
    }

    #[test]
    fn cursor_decoder_rejects_usize_max_overflow_nul_bytes_and_out_of_range_timestamps() {
        let overflow_cursor = "YzE7MTg0NDY3NDQwNzM3MDk1NTE2MTU6Ow";
        assert_eq!(decode_cursor_fields(overflow_cursor), None);
        assert_eq!(
            CarrierShipmentsQuery::validate(
                "CARR-1",
                None,
                None,
                None,
                None,
                None,
                Some(overflow_cursor),
            ),
            Err(CarrierShipmentsRefusal::CursorInvalid)
        );

        let nul_cursor = encode_cursor_fields(&[
            "uc017",
            "CARR-1",
            "",
            "",
            "",
            "delivery_date_asc",
            "2026-04-12",
            "1775934000000000",
            "O-1001\0X",
        ]);
        assert_eq!(
            CarrierShipmentsQuery::validate(
                "CARR-1",
                None,
                None,
                None,
                None,
                None,
                Some(&nul_cursor),
            ),
            Err(CarrierShipmentsRefusal::CursorInvalid)
        );

        let neg_year_micros = Utc
            .with_ymd_and_hms(-5000, 1, 1, 0, 0, 0)
            .unwrap()
            .timestamp_micros()
            .to_string();
        let neg_year_cursor = encode_cursor_fields(&[
            "uc017",
            "CARR-1",
            "",
            "",
            "",
            "delivery_date_asc",
            "2026-04-12",
            &neg_year_micros,
            "O-1001",
        ]);
        assert_eq!(
            CarrierShipmentsQuery::validate(
                "CARR-1",
                None,
                None,
                None,
                None,
                None,
                Some(&neg_year_cursor),
            ),
            Err(CarrierShipmentsRefusal::CursorInvalid)
        );

        assert_eq!(
            CarrierShipmentsQuery::validate(
                "CARR-1",
                None,
                None,
                Some("0000-01-01"),
                None,
                None,
                None,
            ),
            Err(CarrierShipmentsRefusal::DeliveryDateInvalid)
        );
    }

    #[test]
    fn search_treats_percent_underscore_and_backslash_as_literals_in_shipments() {
        let t = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let shipments = vec![
            sample_shipment(
                "O-100_A",
                d,
                t,
                "SW1% 1\\A",
                ShipmentStage::Dispatched {
                    picked_at: t,
                    carrier_id: "CARR-1".to_owned(),
                    tracking_number: "TRK_50%\\9".to_owned(),
                    handed_over_at: t,
                    dispatch_recorded_at: t,
                },
            ),
            sample_shipment(
                "O-100XA",
                d,
                t,
                "SW19 1/A",
                ShipmentStage::Dispatched {
                    picked_at: t,
                    carrier_id: "CARR-1".to_owned(),
                    tracking_number: "TRKX509/9".to_owned(),
                    handed_over_at: t,
                    dispatch_recorded_at: t,
                },
            ),
        ];
        for literal in ["_a", "sw1%", "1\\a", "trk_50%", "%\\9"] {
            let q = CarrierShipmentsQuery::validate(
                "CARR-1",
                Some(literal),
                None,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let res = list_carrier_shipments(&shipments, &q);
            assert_eq!(
                res.items
                    .iter()
                    .map(|s| s.order_number.as_str())
                    .collect::<Vec<_>>(),
                vec!["O-100_A"],
                "literal: {literal}"
            );
        }
    }
}

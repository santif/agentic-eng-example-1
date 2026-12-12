//! Structured refusal parsing aligned with `contracts/refusals.yaml`.
//! @implements ADR-0004, ADR-0005, ADR-0016

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Structured HTTP refusal payload returned by context APIs and edge gateways.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefusalPayload {
    pub refusal: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Enriched refusal error combining HTTP status, optional `Retry-After`, and raw payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiRefusal {
    pub status: u16,
    pub payload: RefusalPayload,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_after_secs: Option<u64>,
}

impl ApiRefusal {
    pub fn code(&self) -> &str {
        &self.payload.refusal
    }

    pub fn human_summary(&self) -> String {
        match self.code() {
            "not-authenticated" => {
                "Authentication required or session expired. Run `the-shop login`.".to_owned()
            }
            "not-authorised" => {
                "Your authenticated role does not permit this operation.".to_owned()
            }
            "route-not-found" => "This endpoint is not available on the target gateway.".to_owned(),
            "rate-limited" => match self.retry_after_secs {
                Some(secs) => format!("Rate limit exceeded; retry after {secs}s."),
                None => "Rate limit exceeded; please retry shortly.".to_owned(),
            },
            "order-request-invalid" => {
                "Order request violated one or more validation rules.".to_owned()
            }
            "below-minimum-order-value" => {
                "Order estimated goods total is below the minimum order value.".to_owned()
            }
            "order-cut-off-reached" => {
                "The order cut-off instant has already been reached.".to_owned()
            }
            "payment-pending" => {
                "Payment is still opening asynchronously; retry with the same details.".to_owned()
            }
            "picking-result-invalid" => {
                "Picking result violated one or more validation rules.".to_owned()
            }
            "outside-refund-window" => {
                "Line refund request is outside the 48-hour post-delivery window.".to_owned()
            }
            "request-identifier-conflict" => {
                "Idempotency-Key was already used with different request details.".to_owned()
            }
            other => format!("Request refused: {other}"),
        }
    }

    /// Formats extra refusal details (violations, problems, windows, minimum totals) as `(label, value)` pairs.
    pub fn detail_pairs(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        if let Some(secs) = self.retry_after_secs {
            out.push(("retry_after".to_owned(), format!("{secs}s")));
        }
        if let Some(violations) = self
            .payload
            .extra
            .get("violations")
            .and_then(Value::as_array)
        {
            for v in violations {
                let kind = v
                    .get("violation")
                    .and_then(Value::as_str)
                    .unwrap_or("violation");
                let mut extras = Vec::new();
                if let Some(code) = v.get("product_code").and_then(Value::as_str) {
                    extras.push(format!("product={code}"));
                }
                if let Some(field) = v.get("field").and_then(Value::as_str) {
                    extras.push(format!("field={field}"));
                }
                if let Some(method) = v.get("selling_method").and_then(Value::as_str) {
                    extras.push(format!("method={method}"));
                }
                if let Some(limit) = v.get("upper_weight_limit_grams").and_then(Value::as_i64) {
                    extras.push(format!("max_grams={limit}"));
                }
                if let Some(pcs) = v.get("requested_pieces").and_then(Value::as_i64) {
                    extras.push(format!("requested_pieces={pcs}"));
                }
                if let Some(cutoff) = v.get("order_cut_off").and_then(Value::as_str) {
                    extras.push(format!("cut_off={cutoff}"));
                }
                let value = if extras.is_empty() {
                    kind.to_owned()
                } else {
                    format!("{kind} ({})", extras.join(", "))
                };
                out.push(("violation".to_owned(), value));
            }
        }
        if let Some(problems) = self.payload.extra.get("problems").and_then(Value::as_array) {
            for p in problems {
                let kind = p
                    .get("problem")
                    .and_then(Value::as_str)
                    .unwrap_or("problem");
                let pos = p
                    .get("line_position")
                    .and_then(Value::as_i64)
                    .map(|n| format!(" (line {n})"))
                    .unwrap_or_default();
                out.push(("problem".to_owned(), format!("{kind}{pos}")));
            }
        }
        if let Some(window) = self.payload.extra.get("window").and_then(Value::as_object) {
            let from = window.get("from").and_then(Value::as_str).unwrap_or("?");
            let to = window.get("to").and_then(Value::as_str).unwrap_or("?");
            out.push(("window".to_owned(), format!("{from} .. {to}")));
        }
        for (k, v) in &self.payload.extra {
            if matches!(k.as_str(), "violations" | "problems" | "window") {
                continue;
            }
            let rendered = match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            out.push((k.clone(), rendered));
        }
        out
    }
}

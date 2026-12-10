//! Billing HTTP request and response DTOs matching `contracts/http/billing.openapi.yaml`.
//! @implements UC-002

use billing_domain::payment::AttemptSummary;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaymentAttemptRequest {
    pub payment_method: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttemptStatusResponse {
    pub order_number: String,
    pub attempt_status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authorized_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decline_reason: Option<String>,
}

impl From<AttemptSummary> for AttemptStatusResponse {
    fn from(s: AttemptSummary) -> Self {
        Self {
            order_number: s.order_number,
            attempt_status: s.attempt_status,
            authorized_cents: s.authorized_cents,
            decline_reason: s.decline_reason,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::Value;

    use super::*;

    #[test]
    fn roundtrips_billing_attempt_authorized_golden_sample_losslessly() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../contracts/samples/http/billing-attempt-authorized.json");
        let text = std::fs::read_to_string(path).unwrap();
        let expected: Value = serde_json::from_str(&text).unwrap();
        let decoded: AttemptStatusResponse = serde_json::from_str(&text).unwrap();
        assert_eq!(serde_json::to_value(&decoded).unwrap(), expected);
    }
}

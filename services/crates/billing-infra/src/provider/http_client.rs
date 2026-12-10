//! HTTP adapter implementing `PaymentProviderPort` against `contracts/external/payment-provider.openapi.yaml`.
//! @implements UC-002, BIL-R002, BIL-R003, BIL-R004, ADR-0007

use std::time::Duration;

use async_trait::async_trait;
use billing_application::ports::PaymentProviderPort;
use billing_domain::payment::{ProviderInstruction, ProviderReply};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};

/// Wire request body matching `InstructionRequest` in `payment-provider.openapi.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum WireInstructionRequest {
    #[serde(rename = "authorize")]
    Authorize {
        order_number: String,
        payment_method: String,
        amount_cents: i64,
        valid_until: String,
    },
    #[serde(rename = "capture")]
    Capture {
        order_number: String,
        amount_cents: i64,
    },
    #[serde(rename = "void")]
    Void { order_number: String },
    #[serde(rename = "pay-out")]
    PayOut {
        order_number: String,
        refund_reference: String,
        amount_cents: i64,
    },
}

impl From<&ProviderInstruction> for WireInstructionRequest {
    fn from(instr: &ProviderInstruction) -> Self {
        match instr {
            ProviderInstruction::Authorize {
                order_number,
                payment_method,
                amount_cents,
                valid_until,
                ..
            } => Self::Authorize {
                order_number: order_number.clone(),
                payment_method: payment_method.clone(),
                amount_cents: *amount_cents,
                valid_until: clock::format_rfc3339_utc(*valid_until),
            },
            ProviderInstruction::Capture {
                order_number,
                amount_cents,
                ..
            } => Self::Capture {
                order_number: order_number.clone(),
                amount_cents: *amount_cents,
            },
            ProviderInstruction::Void { order_number, .. } => Self::Void {
                order_number: order_number.clone(),
            },
            ProviderInstruction::PayOut {
                order_number,
                refund_reference,
                amount_cents,
                ..
            } => Self::PayOut {
                order_number: order_number.clone(),
                refund_reference: refund_reference.clone(),
                amount_cents: *amount_cents,
            },
        }
    }
}

/// Wire reply body matching `InstructionReply` in `payment-provider.openapi.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireInstructionReply {
    pub identifier: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decline_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WireProviderError {
    error: String,
}

#[derive(Clone)]
pub struct HttpPaymentProvider {
    client: Client,
    base_url: String,
    api_key: Option<String>,
}

impl HttpPaymentProvider {
    pub fn new(
        base_url: impl Into<String>,
        api_key: Option<String>,
        timeout: Duration,
    ) -> Result<Self, String> {
        let client = Client::builder()
            .timeout(timeout)
            .build()
            .map_err(|e| format!("failed to build payment provider HTTP client: {e}"))?;
        let trimmed = base_url.into().trim_end_matches('/').to_owned();
        Ok(Self {
            client,
            base_url: trimmed,
            api_key,
        })
    }

    fn apply_auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.api_key {
            Some(key) if !key.trim().is_empty() => req.bearer_auth(key),
            _ => req,
        }
    }
}

#[async_trait]
impl PaymentProviderPort for HttpPaymentProvider {
    async fn instruct(&self, instruction: &ProviderInstruction) -> ProviderReply {
        let url = format!("{}/instructions/{}", self.base_url, instruction.id());
        let body = WireInstructionRequest::from(instruction);
        let req = self.apply_auth(self.client.put(&url).json(&body));
        let resp = match req.send().await {
            Ok(r) => r,
            Err(err) => return ProviderReply::Unavailable(err.to_string()),
        };
        map_http_response(resp, true).await
    }

    async fn inquire(&self, instruction_id: &str) -> ProviderReply {
        let url = format!("{}/instructions/{instruction_id}", self.base_url);
        let req = self.apply_auth(self.client.get(&url));
        let resp = match req.send().await {
            Ok(r) => r,
            Err(err) => return ProviderReply::Unavailable(err.to_string()),
        };
        map_http_response(resp, false).await
    }
}

async fn map_http_response(resp: reqwest::Response, is_put: bool) -> ProviderReply {
    let status = resp.status();
    let text = match resp.text().await {
        Ok(t) => t,
        Err(err) => return ProviderReply::Unavailable(err.to_string()),
    };

    match status {
        StatusCode::OK => decode_reply_body(&text),
        StatusCode::ACCEPTED if is_put => ProviderReply::Pending,
        StatusCode::NOT_FOUND => ProviderReply::NotFound,
        StatusCode::CONFLICT => ProviderReply::Conflict(extract_error_msg(&text)),
        StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED | StatusCode::UNPROCESSABLE_ENTITY => {
            ProviderReply::PermanentError {
                status: status.as_u16(),
                reason: extract_error_msg(&text),
            }
        }
        other if other.is_server_error() || other == StatusCode::TOO_MANY_REQUESTS => {
            ProviderReply::Unavailable(format!(
                "HTTP {}: {}",
                other.as_u16(),
                extract_error_msg(&text)
            ))
        }
        other => ProviderReply::Unavailable(format!(
            "unexpected HTTP {}: {}",
            other.as_u16(),
            extract_error_msg(&text)
        )),
    }
}

fn decode_reply_body(text: &str) -> ProviderReply {
    match serde_json::from_str::<WireInstructionReply>(text) {
        Ok(reply) => match reply.status.as_str() {
            "accepted" => ProviderReply::Accepted,
            "declined" => ProviderReply::Declined(
                reply
                    .decline_reason
                    .unwrap_or_else(|| "declined by provider".to_owned()),
            ),
            "pending" => ProviderReply::Pending,
            other => ProviderReply::Unavailable(format!("unknown provider reply status: {other}")),
        },
        Err(err) => ProviderReply::Unavailable(format!("unreadable provider reply JSON: {err}")),
    }
}

fn extract_error_msg(text: &str) -> String {
    serde_json::from_str::<WireProviderError>(text)
        .map(|e| e.error)
        .unwrap_or_else(|_| text.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::Value;

    use super::*;

    fn samples_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../contracts/samples/http")
    }

    #[test]
    fn roundtrips_all_five_payment_provider_golden_samples_losslessly() {
        let req_files = [
            "provider-authorize-request.json",
            "provider-capture-request.json",
            "provider-void-request.json",
            "provider-payout-request.json",
        ];
        for file in req_files {
            let text = std::fs::read_to_string(samples_dir().join(file)).unwrap();
            let expected: Value = serde_json::from_str(&text).unwrap();
            let decoded: WireInstructionRequest = serde_json::from_str(&text).unwrap();
            let reencoded = serde_json::to_value(&decoded).unwrap();
            assert_eq!(reencoded, expected, "mismatch on {file}");
        }

        let reply_text =
            std::fs::read_to_string(samples_dir().join("provider-reply-accepted.json")).unwrap();
        let expected: Value = serde_json::from_str(&reply_text).unwrap();
        let decoded: WireInstructionReply = serde_json::from_str(&reply_text).unwrap();
        let reencoded = serde_json::to_value(&decoded).unwrap();
        assert_eq!(reencoded, expected);
    }
}

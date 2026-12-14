//! Typed async HTTP client for The Shop context edge gateways (`ordering`, `billing`, `shipping`).
//! @implements ADR-0005, ADR-0016, ADR-0017, UC-001, UC-002, UC-003, UC-005, UC-006, UC-007, UC-008, UC-009, UC-010, UC-011, UC-012, UC-013, UC-014, UC-015, UC-016, UC-017

use std::time::Duration;

use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderValue, RETRY_AFTER};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use thiserror::Error;
use uuid::Uuid;

use crate::models::{
    AddProductRequest, AttemptStatusResponse, CancellationResponse, CarrierShipmentListResponse,
    CarrierShipmentsQuery, CatalogueProductListResponse, CatalogueProductsQuery,
    CustomerOrderListResponse, CustomerOrdersQuery, DeliveryConfirmationResponse,
    DeliveryOutcomeRequest, DispatchConfirmationResponse, DispatchRequest, LineRefundRequest,
    OfferStatusRequest, OfferedCatalogueQuery, OfferedCatalogueResponse, OrderViewResponse,
    PaymentAttemptRequest, PickingConfirmationResponse, PickingListResponse, PickingResultRequest,
    PlaceOrderRequest, PlacedOrderResponse, ProductConfirmationResponse, ProductPriceRequest,
    RefundResponse,
};
use crate::refusal::{ApiRefusal, RefusalPayload};

/// Context edge gateway base URLs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct GatewayEndpoints {
    pub ordering: String,
    pub billing: String,
    pub shipping: String,
}

impl Default for GatewayEndpoints {
    fn default() -> Self {
        Self {
            ordering: "http://127.0.0.1:8081".to_owned(),
            billing: "http://127.0.0.1:8082".to_owned(),
            shipping: "http://127.0.0.1:8083".to_owned(),
        }
    }
}

/// API call error taxonomy separating authentication, authorization, domain refusals, and transport failures.
#[derive(Debug, Error)]
pub enum ApiError {
    #[error("unauthenticated (HTTP {}): {}", .0.status, .0.code())]
    Unauthenticated(ApiRefusal),
    #[error("unauthorised (HTTP {}): {}", .0.status, .0.code())]
    Unauthorised(ApiRefusal),
    #[error("domain refusal (HTTP {}): {}", .0.status, .0.code())]
    Refusal(ApiRefusal),
    #[error("upstream or server error (HTTP {status}): {body}")]
    ServerError { status: u16, body: String },
    #[error("HTTP transport error: {0}")]
    Transport(String),
    #[error("response decoding error: {0}")]
    Decode(String),
}

/// Result wrapper carrying HTTP status, response body, and the `Idempotency-Key` used (if applicable).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApiOutcome<T> {
    pub status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
    pub data: T,
}

/// Outcome of probing an upcoming read-query collection endpoint (`GET /ordering/products`, etc.)
/// so the client works cleanly both before and after Hito 3 read-queries merge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "availability", rename_all = "kebab-case")]
pub enum CollectionQueryOutcome {
    Available { data: Value },
    NotYetSupported { endpoint: String, message: String },
}

/// Generates a fresh UUIDv4 `Idempotency-Key`.
pub fn new_idempotency_key() -> String {
    Uuid::new_v4().to_string()
}

/// Stateless client sending `Authorization: Bearer <JWT>` to the three context edge gateways.
#[derive(Debug, Clone)]
pub struct ShopApiClient {
    http: reqwest::Client,
    endpoints: GatewayEndpoints,
    bearer_token: Option<String>,
}

impl ShopApiClient {
    pub fn new(
        endpoints: GatewayEndpoints,
        bearer_token: Option<String>,
    ) -> Result<Self, ApiError> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| ApiError::Transport(e.to_string()))?;
        Ok(Self {
            http,
            endpoints,
            bearer_token,
        })
    }

    pub fn endpoints(&self) -> &GatewayEndpoints {
        &self.endpoints
    }

    pub fn set_bearer_token(&mut self, token: Option<String>) {
        self.bearer_token = token;
    }

    fn base_url(&self, context: &str) -> &str {
        match context {
            "ordering" => self.endpoints.ordering.trim_end_matches('/'),
            "billing" => self.endpoints.billing.trim_end_matches('/'),
            "shipping" => self.endpoints.shipping.trim_end_matches('/'),
            _ => self.endpoints.ordering.trim_end_matches('/'),
        }
    }

    fn auth_headers(&self, idempotency_key: Option<&str>) -> Result<HeaderMap, ApiError> {
        let mut headers = HeaderMap::new();
        if let Some(tok) = &self.bearer_token {
            let val = HeaderValue::from_str(&format!("Bearer {tok}"))
                .map_err(|e| ApiError::Transport(e.to_string()))?;
            headers.insert(AUTHORIZATION, val);
        }
        if let Some(key) = idempotency_key {
            let val = HeaderValue::from_str(key).map_err(|e| ApiError::Transport(e.to_string()))?;
            headers.insert("Idempotency-Key", val);
        }
        Ok(headers)
    }

    async fn send_json<Req: Serialize, Resp: DeserializeOwned>(
        &self,
        context: &str,
        method: reqwest::Method,
        path: &str,
        idempotency_key: Option<String>,
        body: Option<&Req>,
    ) -> Result<ApiOutcome<Resp>, ApiError> {
        self.send_json_with_query::<(), Req, Resp>(
            context,
            method,
            path,
            None,
            idempotency_key,
            body,
        )
        .await
    }

    async fn send_json_with_query<Q: Serialize, Req: Serialize, Resp: DeserializeOwned>(
        &self,
        context: &str,
        method: reqwest::Method,
        path: &str,
        query: Option<&Q>,
        idempotency_key: Option<String>,
        body: Option<&Req>,
    ) -> Result<ApiOutcome<Resp>, ApiError> {
        let url = format!("{}{}", self.base_url(context), path);
        let headers = self.auth_headers(idempotency_key.as_deref())?;
        let mut req = self.http.request(method, &url).headers(headers);
        if let Some(q) = query {
            req = req.query(q);
        }
        if let Some(payload) = body {
            req = req.header(CONTENT_TYPE, "application/json").json(payload);
        }

        let resp = req
            .send()
            .await
            .map_err(|e| ApiError::Transport(e.to_string()))?;
        let status = resp.status().as_u16();
        let retry_after_secs = resp
            .headers()
            .get(RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok());
        let text = resp
            .text()
            .await
            .map_err(|e| ApiError::Transport(e.to_string()))?;

        if (200..300).contains(&status) {
            let data = serde_json::from_str::<Resp>(&text)
                .map_err(|e| ApiError::Decode(format!("{e}: {text}")))?;
            return Ok(ApiOutcome {
                status,
                idempotency_key,
                data,
            });
        }

        if let Ok(payload) = serde_json::from_str::<RefusalPayload>(&text) {
            let refusal = ApiRefusal {
                status,
                payload,
                retry_after_secs,
            };
            return Err(match status {
                401 => ApiError::Unauthenticated(refusal),
                403 => ApiError::Unauthorised(refusal),
                500..=599 => ApiError::ServerError { status, body: text },
                _ => ApiError::Refusal(refusal),
            });
        }

        Err(ApiError::ServerError { status, body: text })
    }

    /// Probes `/healthz` on one context gateway.
    pub async fn check_health(&self, context: &str) -> Result<u16, ApiError> {
        let url = format!("{}/healthz", self.base_url(context));
        let resp = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|e| ApiError::Transport(e.to_string()))?;
        Ok(resp.status().as_u16())
    }

    // --- Ordering (Customer) ---

    /// UC-001: Place an order (`POST /ordering/orders`).
    pub async fn place_order(
        &self,
        req: &PlaceOrderRequest,
        idempotency_key: Option<String>,
    ) -> Result<ApiOutcome<PlacedOrderResponse>, ApiError> {
        let key = idempotency_key.unwrap_or_else(new_idempotency_key);
        self.send_json(
            "ordering",
            reqwest::Method::POST,
            "/ordering/orders",
            Some(key),
            Some(req),
        )
        .await
    }

    /// UC-010: Track an order (`GET /ordering/orders/{order_number}`).
    pub async fn track_order(
        &self,
        order_number: &str,
    ) -> Result<ApiOutcome<OrderViewResponse>, ApiError> {
        self.send_json::<(), OrderViewResponse>(
            "ordering",
            reqwest::Method::GET,
            &format!("/ordering/orders/{order_number}"),
            None,
            None,
        )
        .await
    }

    /// UC-003: Cancel an order (`PUT /ordering/orders/{order_number}/cancellation`).
    pub async fn cancel_order(
        &self,
        order_number: &str,
        idempotency_key: Option<String>,
    ) -> Result<ApiOutcome<CancellationResponse>, ApiError> {
        let key = idempotency_key.unwrap_or_else(new_idempotency_key);
        self.send_json::<(), CancellationResponse>(
            "ordering",
            reqwest::Method::PUT,
            &format!("/ordering/orders/{order_number}/cancellation"),
            Some(key),
            None,
        )
        .await
    }

    /// UC-009: Request a line refund (`POST /ordering/orders/{order_number}/line-refunds`).
    pub async fn request_line_refund(
        &self,
        order_number: &str,
        req: &LineRefundRequest,
        idempotency_key: Option<String>,
    ) -> Result<ApiOutcome<RefundResponse>, ApiError> {
        let key = idempotency_key.unwrap_or_else(new_idempotency_key);
        self.send_json(
            "ordering",
            reqwest::Method::POST,
            &format!("/ordering/orders/{order_number}/line-refunds"),
            Some(key),
            Some(req),
        )
        .await
    }

    // --- Billing (Customer) ---

    /// UC-002: Pay for an order (`POST /billing/payments/{order_number}/attempts`).
    ///
    /// When `wait_until_settled` is `true`, transparently retries `404 payment-pending` (without
    /// consuming the `Idempotency-Key`) and `202 processing` (reusing the exact same
    /// `Idempotency-Key` per contract) up to `max_polls` attempts.
    pub async fn pay_for_order(
        &self,
        order_number: &str,
        req: &PaymentAttemptRequest,
        idempotency_key: Option<String>,
        wait_until_settled: bool,
        poll_interval: Duration,
        max_polls: usize,
    ) -> Result<ApiOutcome<AttemptStatusResponse>, ApiError> {
        let key = idempotency_key.unwrap_or_else(new_idempotency_key);
        let path = format!("/billing/payments/{order_number}/attempts");
        let attempts = if wait_until_settled {
            max_polls.max(1)
        } else {
            1
        };

        for idx in 0..attempts {
            match self
                .send_json::<PaymentAttemptRequest, AttemptStatusResponse>(
                    "billing",
                    reqwest::Method::POST,
                    &path,
                    Some(key.clone()),
                    Some(req),
                )
                .await
            {
                Ok(outcome) => {
                    if wait_until_settled
                        && outcome.status == 202
                        && outcome.data.attempt_status == "processing"
                        && idx + 1 < attempts
                    {
                        tokio::time::sleep(poll_interval).await;
                        continue;
                    }
                    return Ok(outcome);
                }
                Err(ApiError::Refusal(refusal))
                    if wait_until_settled
                        && refusal.status == 404
                        && refusal.code() == "payment-pending"
                        && idx + 1 < attempts =>
                {
                    tokio::time::sleep(poll_interval).await;
                    continue;
                }
                Err(err) => return Err(err),
            }
        }

        unreachable!("attempts >= 1 always returns on final iteration")
    }

    // --- Ordering (Merchandiser) ---

    /// UC-011: Add a product (`POST /ordering/products`).
    pub async fn add_product(
        &self,
        req: &AddProductRequest,
        idempotency_key: Option<String>,
    ) -> Result<ApiOutcome<ProductConfirmationResponse>, ApiError> {
        let key = idempotency_key.unwrap_or_else(new_idempotency_key);
        self.send_json(
            "ordering",
            reqwest::Method::POST,
            "/ordering/products",
            Some(key),
            Some(req),
        )
        .await
    }

    /// UC-012: Set a product price (`PUT /ordering/products/{code}/price`).
    pub async fn set_product_price(
        &self,
        code: &str,
        req: &ProductPriceRequest,
        idempotency_key: Option<String>,
    ) -> Result<ApiOutcome<ProductConfirmationResponse>, ApiError> {
        let key = idempotency_key.unwrap_or_else(new_idempotency_key);
        self.send_json(
            "ordering",
            reqwest::Method::PUT,
            &format!("/ordering/products/{code}/price"),
            Some(key),
            Some(req),
        )
        .await
    }

    /// UC-013: Change product offer status (`PUT /ordering/products/{code}/offer-status`).
    pub async fn change_offer_status(
        &self,
        code: &str,
        req: &OfferStatusRequest,
        idempotency_key: Option<String>,
    ) -> Result<ApiOutcome<ProductConfirmationResponse>, ApiError> {
        let key = idempotency_key.unwrap_or_else(new_idempotency_key);
        self.send_json(
            "ordering",
            reqwest::Method::PUT,
            &format!("/ordering/products/{code}/offer-status"),
            Some(key),
            Some(req),
        )
        .await
    }

    // --- Shipping (Picker) ---

    /// UC-005: View the picking list (`GET /shipping/picking-list`).
    pub async fn view_picking_list(&self) -> Result<ApiOutcome<PickingListResponse>, ApiError> {
        self.send_json::<(), PickingListResponse>(
            "shipping",
            reqwest::Method::GET,
            "/shipping/picking-list",
            None,
            None,
        )
        .await
    }

    /// UC-006: Pick a shipment (`PUT /shipping/shipments/{order_number}/picking-result`).
    pub async fn pick_shipment(
        &self,
        order_number: &str,
        req: &PickingResultRequest,
        idempotency_key: Option<String>,
    ) -> Result<ApiOutcome<PickingConfirmationResponse>, ApiError> {
        let key = idempotency_key.unwrap_or_else(new_idempotency_key);
        self.send_json(
            "shipping",
            reqwest::Method::PUT,
            &format!("/shipping/shipments/{order_number}/picking-result"),
            Some(key),
            Some(req),
        )
        .await
    }

    // --- Shipping (Carrier) ---

    /// UC-007: Dispatch a shipment (`PUT /shipping/shipments/{order_number}/dispatch`).
    pub async fn dispatch_shipment(
        &self,
        order_number: &str,
        req: &DispatchRequest,
    ) -> Result<ApiOutcome<DispatchConfirmationResponse>, ApiError> {
        self.send_json(
            "shipping",
            reqwest::Method::PUT,
            &format!("/shipping/shipments/{order_number}/dispatch"),
            None,
            Some(req),
        )
        .await
    }

    /// UC-008: Report a delivery outcome (`PUT /shipping/shipments/{order_number}/delivery-outcome`).
    pub async fn report_delivery_outcome(
        &self,
        order_number: &str,
        req: &DeliveryOutcomeRequest,
    ) -> Result<ApiOutcome<DeliveryConfirmationResponse>, ApiError> {
        self.send_json(
            "shipping",
            reqwest::Method::PUT,
            &format!("/shipping/shipments/{order_number}/delivery-outcome"),
            None,
            Some(req),
        )
        .await
    }

    // --- Paginated collection read-queries (UC-014..UC-017) ---

    /// UC-014: Browse the offered catalogue (`GET /ordering/catalogue`, role: `customer`).
    pub async fn browse_offered_catalogue(
        &self,
        query: &OfferedCatalogueQuery,
    ) -> Result<ApiOutcome<OfferedCatalogueResponse>, ApiError> {
        self.send_json_with_query::<OfferedCatalogueQuery, (), OfferedCatalogueResponse>(
            "ordering",
            reqwest::Method::GET,
            "/ordering/catalogue",
            Some(query),
            None,
            None,
        )
        .await
    }

    /// UC-015: List catalogue products (`GET /ordering/products`, role: `merchandiser`).
    pub async fn list_catalogue_products(
        &self,
        query: &CatalogueProductsQuery,
    ) -> Result<ApiOutcome<CatalogueProductListResponse>, ApiError> {
        self.send_json_with_query::<CatalogueProductsQuery, (), CatalogueProductListResponse>(
            "ordering",
            reqwest::Method::GET,
            "/ordering/products",
            Some(query),
            None,
            None,
        )
        .await
    }

    /// UC-016: List customer orders (`GET /ordering/orders`, role: `customer`).
    pub async fn list_customer_orders(
        &self,
        query: &CustomerOrdersQuery,
    ) -> Result<ApiOutcome<CustomerOrderListResponse>, ApiError> {
        self.send_json_with_query::<CustomerOrdersQuery, (), CustomerOrderListResponse>(
            "ordering",
            reqwest::Method::GET,
            "/ordering/orders",
            Some(query),
            None,
            None,
        )
        .await
    }

    /// UC-017: List carrier shipments (`GET /shipping/shipments`, role: `carrier`).
    pub async fn list_carrier_shipments(
        &self,
        query: &CarrierShipmentsQuery,
    ) -> Result<ApiOutcome<CarrierShipmentListResponse>, ApiError> {
        self.send_json_with_query::<CarrierShipmentsQuery, (), CarrierShipmentListResponse>(
            "shipping",
            reqwest::Method::GET,
            "/shipping/shipments",
            Some(query),
            None,
            None,
        )
        .await
    }

    async fn query_optional_collection<Q: Serialize>(
        &self,
        context: &str,
        path: &str,
        query: Option<&Q>,
    ) -> Result<CollectionQueryOutcome, ApiError> {
        match self
            .send_json_with_query::<Q, (), Value>(
                context,
                reqwest::Method::GET,
                path,
                query,
                None,
                None,
            )
            .await
        {
            Ok(outcome) => Ok(CollectionQueryOutcome::Available { data: outcome.data }),
            Err(ApiError::Refusal(r))
                if r.status == 404 && r.code() == "route-not-found"
                    || r.status == 405 && r.code() == "method-not-allowed" =>
            {
                Ok(CollectionQueryOutcome::NotYetSupported {
                    endpoint: format!("GET {path}"),
                    message: "Collection read-query endpoint is not enabled on this gateway."
                        .to_owned(),
                })
            }
            Err(err) => Err(err),
        }
    }

    /// `GET /ordering/catalogue` (`UC-014`, customer) with optional fallback for legacy gateways.
    pub async fn list_offered_catalogue(
        &self,
        query: &OfferedCatalogueQuery,
    ) -> Result<CollectionQueryOutcome, ApiError> {
        self.query_optional_collection("ordering", "/ordering/catalogue", Some(query))
            .await
    }

    /// `GET /ordering/products` (`UC-015`, merchandiser) with optional fallback for legacy gateways.
    pub async fn list_products(
        &self,
        query: &CatalogueProductsQuery,
    ) -> Result<CollectionQueryOutcome, ApiError> {
        self.query_optional_collection("ordering", "/ordering/products", Some(query))
            .await
    }

    /// `GET /ordering/orders` (`UC-016`, customer) with optional fallback for legacy gateways.
    pub async fn list_orders(
        &self,
        query: &CustomerOrdersQuery,
    ) -> Result<CollectionQueryOutcome, ApiError> {
        self.query_optional_collection("ordering", "/ordering/orders", Some(query))
            .await
    }

    /// `GET /shipping/shipments` (`UC-017`, carrier) with optional fallback for legacy gateways.
    pub async fn list_shipments(
        &self,
        query: &CarrierShipmentsQuery,
    ) -> Result<CollectionQueryOutcome, ApiError> {
        self.query_optional_collection("shipping", "/shipping/shipments", Some(query))
            .await
    }
}

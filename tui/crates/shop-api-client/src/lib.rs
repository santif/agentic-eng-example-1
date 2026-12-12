//! Typed HTTP client for The Shop context edge gateways (`ordering`, `billing`, `shipping`).
//! @implements ADR-0005, ADR-0011, ADR-0015, ADR-0016

pub mod client;
pub mod models;
pub mod refusal;
pub mod time;

pub use client::{
    ApiError, ApiOutcome, CollectionQueryOutcome, GatewayEndpoints, ShopApiClient,
    new_idempotency_key,
};
pub use models::*;
pub use refusal::{ApiRefusal, RefusalPayload};
pub use time::{format_in_shop_time, format_wire_utc_in_shop_time, now_shop_display, now_utc_wire};

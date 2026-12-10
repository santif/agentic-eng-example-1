//! Billing infrastructure layer: PostgreSQL store, NATS JetStream event codecs/worker,
//! and HTTP payment provider adapter.
//! @implements UC-002, UC-004, BIL-R001, BIL-R002, BIL-R003, BIL-R004, ADR-0005, ADR-0006, ADR-0007

pub mod messaging;
pub mod persistence;
pub mod provider;

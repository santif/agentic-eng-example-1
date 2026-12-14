//! Shipping infrastructure layer: PostgreSQL store and NATS JetStream event adapters.
//! @implements UC-005, UC-006, UC-007, UC-008, UC-017, SHP-R001, SHP-R002, ADR-0005, ADR-0006

pub mod messaging;
pub mod persistence;

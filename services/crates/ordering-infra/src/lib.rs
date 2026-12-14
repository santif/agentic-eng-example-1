//! Ordering infrastructure layer: normalized PostgreSQL store and NATS JetStream event adapters.
//! @implements UC-001, UC-003, UC-009, UC-010, UC-011, UC-012, UC-013, UC-014, UC-015, UC-016, ORD-R001, ORD-R002, ORD-R003, ORD-R004, ORD-R005, ORD-R006, ORD-R007, ORD-R008, ORD-R009, ADR-0005, ADR-0006

pub mod messaging;
pub mod persistence;

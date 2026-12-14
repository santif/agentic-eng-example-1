//! Ordering application layer: canonical request fingerprints, persistence ports,
//! command use cases, read queries, and idempotent event reaction handlers.
//! @implements UC-001, UC-003, UC-009, UC-010, UC-011, UC-012, UC-013, UC-014, UC-015, UC-016, ORD-R001, ORD-R002, ORD-R003, ORD-R004, ORD-R005, ORD-R006, ORD-R007, ORD-R008, ORD-R009, BR-GEN-001, BR-GEN-002, BR-GEN-003, BR-GEN-004, ADR-0003

pub mod fingerprints;
pub mod ports;
pub mod use_cases;

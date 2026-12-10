//! Billing application layer: payment fingerprints, ports, use cases (UC-002, UC-004),
//! event reactions (BIL-R001..R004), and scheduler reconciliation.
//! @implements UC-002, UC-004, BIL-R001, BIL-R002, BIL-R003, BIL-R004, BR-GEN-001, ADR-0003, ADR-0007

pub mod fingerprints;
pub mod ports;
pub mod use_cases;

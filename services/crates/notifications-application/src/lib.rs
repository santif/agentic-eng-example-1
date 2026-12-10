//! Notifications application layer: transactional ports, NTF-R001..NTF-R009 reactions,
//! and decoupled mail delivery loop (`notifications-mailer`).
//! @implements NTF-R001, NTF-R002, NTF-R003, NTF-R004, NTF-R005, NTF-R006, NTF-R007, NTF-R008, NTF-R009, FR-GEN-008, ADR-0007

pub mod ports;
pub mod use_cases;

//! Notifications infrastructure layer: normalized PostgreSQL store and NATS JetStream event adapters.
//! @implements NTF-R001, NTF-R002, NTF-R003, NTF-R004, NTF-R005, NTF-R006, NTF-R007, NTF-R008, NTF-R009, ADR-0005, ADR-0006, ADR-0007

pub mod messaging;
pub mod persistence;

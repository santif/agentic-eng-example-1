# Design Guides

- [Data model standards](data-model-standards.md) - This guide specifies the normative relational persistence rules, stage constraints, bookkeeping tables, and canonical request fingerprinting for all production schemas.
- [Edge security and external adapter contracts](edge-and-adapters.md) - This guide specifies gateway authentication, uniform malformed-input refusals, payment provider protocol semantics, and mail delivery guarantees.
- [DMMF modeling guide](modeling-guide.md) - This guide maps the classified OKF v0.3 taxonomy to Domain Modeling Made Functional constructs and links every resolved architectural decision.
- [Reference architecture](reference-architecture.md) - This guide defines the dual-form system architecture: a pure in-memory Gleam executable reference and a multi-process Rust production deployment.
- [Design-to-production translation guide](translation-guide.md) - This guide specifies the deterministic mapping from OKF concepts and Gleam reference modules to Rust production crates, traceability headers, and deliberate differences.

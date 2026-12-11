---
type: Architecture Decision
title: "ADR-0012 Unified Rust DMMF implementation and in-memory verification"
description: "Consolidate DMMF domain modeling, fast zero-container in-memory cross-context verification, and production distributed services onto a single Rust workspace, retiring the separate Gleam reference."
tags: [ordering, billing, shipping, notifications, decision, architecture]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-11T12:10:00Z" }
x-spec-id: ADR-0012
---

# Context

[ADR-0001](adr-0001-pure-in-memory-functional-reference.md) introduced a pure in-memory Gleam reference (`design/`, `kit/gleam/`) alongside the production Rust workspace (`services/`, `kit/rust/`). Once each bounded context in Rust was structured into strict Cargo-enforced DMMF crates (`<context>-domain` with zero I/O or serialization dependencies, `<context>-application` over explicit traits, `<context>-infra`, and `<context>-presentation`) and [ADR-0010](adr-0010-deterministic-attested-computations.md) designated Rust as the sole runtime for deterministic OKF v0.3 *Attested Computations*, maintaining a second implementation in Gleam duplicated ~22,500 lines of domain types, workflows, wire DTOs, fingerprints, unit tests, and toolkit packages across every requirement while requiring a separate BEAM/Erlang toolchain and reconciling cross-runtime standard-library differences that never exist in production.

# Decision

Supersede [ADR-0001](adr-0001-pure-in-memory-functional-reference.md) and consolidate all executable domain modeling, fast in-memory verification, and distributed production services onto the single Rust workspace (`services/` and `kit/rust/`):

1. **Pure DMMF crates in Rust:** Model every classified OKF concept, invariant, and decision directly in `services/crates/<context>-domain` (zero `async`, `serde`, persistence, messaging, HTTP, or cross-context dependencies) and orchestrate `load -> decide -> commit` workflows over explicit port traits in `services/crates/<context>-application`.
2. **Sub-second zero-container in-memory verification in Rust:** Maintain lightweight in-memory store, ordered bus, adjustable clock (`ManualClock`), and scripted provider/mailer test adapters in `services/crates/shop-runtime/tests/in_memory_shop_test.rs` plus centralized 100% `contracts/samples/manifest.json` round-trip verification in `services/crates/shop-runtime/tests/contract_samples_test.rs`.
3. **Retire Gleam artifacts and dual-language translation steps:** Remove `design/`, `kit/gleam/`, and BEAM toolchain dependencies, and streamline the repository skills and `specctl trace` checks to verify Rust domain rule coverage and `# Examples` unit-test floors directly against `kb/` and `contracts/`.

# Consequences

- Every business rule, workflow, DTO, and toolkit primitive is authored and maintained in one type-safe language and one toolchain, eliminating Gleam-to-Rust translation overhead and BEAM/Rust runtime impedance mismatches.
- Running `cargo test --workspace` executes domain `# Examples` unit tests, 100% golden-sample contract round-trips, architectural boundary checks, and multi-context in-memory HTTP/event/race workflows in milliseconds with zero external containers, exercising the exact production Rust domain, application, router, and event DTO code.
- Deterministic OKF v0.3 *Attested Computations* ([ADR-0010](adr-0010-deterministic-attested-computations.md)) and live containerized E2E/race verification remain unchanged and authoritative.

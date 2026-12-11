---
type: Architecture Decision
title: "ADR-0001 Pure in-memory functional reference in Gleam"
description: "Keep the Gleam executable design strictly pure and in-memory, reserving production database and broker adapters for Rust services."
tags: [ordering, billing, shipping, notifications, decision, architecture]
status: deprecated
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-11T13:40:00Z" }
superseded_by: "adr-0012-unified-rust-dmmf-and-in-memory-verification.md"
x-spec-id: ADR-0001
---

# Context

The monorepo maintains both an executable functional reference (`design/`, Gleam) modeled after DMMF and a production distributed deployment (`services/`, Rust). Maintaining full PostgreSQL and NATS JetStream adapters inside Gleam duplicates infrastructure maintenance across every requirement and introduces language-specific driver workarounds that do not translate to Rust.

# Decision

Keep `design/` strictly pure and in-memory: domain types, pure decision functions, workflow ports, contract validators, HTTP routing/DTOs, and in-memory stores/bus/simulators. Production persistence, messaging, gateways, and external I/O adapters reside exclusively in `services/` and `kit/rust/`, governed by machine-readable specs in `contracts/`.

# Consequences

- Running the entire Gleam design test suite requires zero external containers and finishes in seconds.
- New business requirements require implementing real persistence and transport adapters exactly once (in Rust), while still verifying pure DMMF semantics and wire contracts in Gleam.
- Gleam-specific transport or pool workarounds never exist in the codebase.

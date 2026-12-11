---
type: Architecture Decision
title: "ADR-0004 Machine-readable interface and data contracts"
description: "Maintain normative OpenAPI specs, Event JSON Schemas, refusal/edge catalogues, relational data invariants, and golden JSON samples in contracts/."
tags: [ordering, billing, shipping, notifications, decision, architecture]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-11T12:10:00Z" }
x-spec-id: ADR-0004
---

# Context

When HTTP routes, event payloads, refusal codes, optional-field omission rules, and relational invariants live only inside source code, maintaining consistency across autonomous bounded contexts, edge gateways, SQL schemas, and verification suites degrades into manual inspection and drift.

# Decision

Publish machine-readable contracts under `contracts/` as the single normative wire and schema boundary:

- `contracts/http/<context>.openapi.yaml`
- `contracts/external/payment-provider.openapi.yaml`
- `contracts/events/<topic>.schema.json`
- `contracts/refusals.yaml`
- `contracts/edge.yaml`
- `contracts/data/<context>.yaml`
- `contracts/samples/` (golden HTTP and event JSON payloads indexed in `contracts/samples/manifest.json`)

`specctl contracts check` and Rust contract round-trip tests (`services/crates/shop-runtime/tests/contract_samples_test.rs`) validate serialization, decoding, and 100% golden-sample coverage against `contracts/` automatically in CI.

# Consequences

- Wire drift, renamed fields, timestamp precision discrepancies, or missing refusal codes fail automated tests immediately.
- Gateway authorization policies and SQL schema reviews become mechanical checks against declared specs.

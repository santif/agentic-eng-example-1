---
type: Design Guide
title: "DMMF modeling guide"
description: "This guide maps the classified OKF v0.3 taxonomy to Domain Modeling Made Functional constructs and links every resolved architectural decision."
tags: [ordering, billing, shipping, notifications, design, architecture]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:30:00-03:00" }
---

# Overview

This guide maps the classified OKF v0.3 artifacts of this knowledge bundle to the design stages of Scott Wlaschin's *Domain Modeling Made Functional* (DMMF) and records where each architectural decision is resolved in [decisions/](../decisions/index.md). Technical design terminology stays confined to `design/`, `decisions/`, and the `DMMF correspondence` column of [Domain taxonomy](../overview/taxonomy.md).

# Taxonomy-to-DMMF correspondence

| DMMF construct | Bundle artifact and metadata | Architectural resolution |
| :---- | :---- | :---- |
| Ubiquitous language | [concepts/](../concepts/index.md), [Concept model](../overview/concept-model.md) | Owned per bounded context via `x-spec-owner-context`. |
| Bounded contexts | [contexts/](../contexts/index.md) | Four autonomous contexts: [Ordering](../contexts/ordering.md), [Billing](../contexts/billing.md), [Shipping](../contexts/shipping.md), and [Notifications](../contexts/notifications.md); product catalogue resides in Ordering ([ADR-0008](../decisions/adr-0008-tracking-view-and-catalogue-placement.md)). |
| Context map and contracts | [events/](../events/index.md), [Order journey](../overview/order-journey.md) | Normative OpenAPI, Event JSON Schemas, refusal/edge catalogues, and golden samples in `contracts/` ([ADR-0004](../decisions/adr-0004-machine-readable-interface-contracts.md)). |
| Simple constrained types | `x-spec-concept-kind: identifier`, `measure`, `temporal`; `x-spec-rule-scope: value` | Opaque newtypes with smart constructors; exact rational amounts remain distinct from whole-cent money amounts. |
| Record types (`AND`) | `x-spec-concept-kind: composite`, `part`, and per-stage sections of `subject` | Typed records in Gleam and structs in Rust. |
| Choice types (`OR`) | `x-spec-concept-kind: choice`, `category`, and categorization schemes | Exhaustive sum types (`type` in Gleam, `enum` in Rust). |
| State machines | `Stage properties` in lifecycle `subject` concepts and `payment-attempt` | Distinct per-stage types wrapped in one aggregate union. |
| Pure calculations | `x-spec-rule-kind: definitional`, `x-spec-rule-scope: derivation` or `classification` | Pure functions taking explicit values and timestamps. |
| Single-boundary invariants | `x-spec-rule-scope: structure`, `transition` | Checked inside aggregate construction and stage transitions. |
| Workflow dependencies | `Required inputs` in [use cases](../use-cases/index.md) and [reactions](../reactions/index.md); `x-spec-rule-scope: context-wide` | Explicit function/trait ports injected at the context composition root. |
| Command and scheduled workflows | `x-spec-operation-kind: command`, `scheduled-action` | Uniform `load -> decide -> commit` workflow pipelines with `accumulate` or `short-circuit` validation. |
| Event-driven reactions | [reactions/](../reactions/index.md); `x-spec-rule-scope: cross-context` | Asynchronous reactions over a single ordered durable stream ([ADR-0006](../decisions/adr-0006-single-stream-ordered-event-delivery.md)). |
| CQRS read views | `x-spec-operation-kind: query` ([UC-005](../use-cases/uc-005-view-the-picking-list.md), [UC-010](../use-cases/uc-010-track-an-order.md)) | Read views maintained alongside aggregates inside their owning contexts ([ADR-0008](../decisions/adr-0008-tracking-view-and-catalogue-placement.md)). |
| Anti-corruption layers | `External counterparties` in [Billing](../contexts/billing.md), [Shipping](../contexts/shipping.md), and [Notifications](../contexts/notifications.md) | Explicit adapter protocols and failure semantics ([ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)). |
| Verification and attestation | `# Examples` in [rules/](../rules/index.md); [Worked example](../overview/worked-example.md); [Cross-context timing scenarios](../overview/order-journey.md#cross-context-timing-scenarios) | Fast in-memory tests in Gleam plus deterministic Rust *Attested Computations* ([ADR-0010](../decisions/adr-0010-deterministic-attested-computations.md)). |

# Chapter-by-chapter DMMF workflow

- **Chapters 1–2 (Domain discovery):** [contexts/](../contexts/index.md), [events/](../events/index.md), [use-cases/](../use-cases/index.md), and [reactions/](../reactions/index.md) define bounded contexts, triggers, contracts, and reactions.
- **Chapter 3 (Functional architecture):** Every context decides exclusively from its own state and communicates asynchronously via [events/](../events/index.md) ([FR-GEN-005](../requirements/general.md#contexts-and-announcements) through [FR-GEN-011](../requirements/general.md#contexts-and-announcements)).
- **Chapters 4–5 (Algebraic types):** Process one `x-spec-owner-context` at a time. Map `identifier`, `measure`, and `temporal` to opaque wrappers; `composite` to records; `choice` and `category` to tagged unions; lifecycle `subject` stages to distinct per-stage types matching each `Stage properties` table. Concepts marked `x-spec-owner-context: shared` receive local types in each bounded context.
- **Chapter 6 (Integrity and consistency):** Map `x-spec-rule-scope` mechanically: `value` → smart constructors; `derivation`/`classification` → pure functions; `structure` → boundary invariants; `transition` → stage-typed transition functions; `context-wide` → workflow port checks; `cross-context` → event reactions.
- **Chapters 7–10 (Pipelines, errors, dependencies):** Map every `command`, `scheduled-action`, and reaction to a pipeline whose explicit dependencies match `Required inputs` and whose error union matches `Refusal outcomes`. Use applicative error accumulation where `x-spec-validation-mode: accumulate` ([UC-001](../use-cases/uc-001-place-an-order.md), [UC-006](../use-cases/uc-006-pick-a-shipment.md)) and monadic short-circuiting where `short-circuit`.
- **Chapters 11–12 (Serialization and persistence):** Keep DTOs isolated at `infra/` and `presentation/` boundaries; validate wire parity against `contracts/`; enforce relational persistence without `json`/`jsonb` ([ADR-0002](../decisions/adr-0002-normalized-relational-persistence.md)) and SHA-256 request fingerprinting ([ADR-0003](../decisions/adr-0003-canonical-request-fingerprint.md)).
- **Chapter 13 (Evolution):** New capabilities localize inside a single bounded context whenever possible, evolving `kb/`, `contracts/`, `design/`, `services/`, and attestations atomically in one change.

# Resolved architectural decisions

- **Pure in-memory Gleam reference:** [ADR-0001](../decisions/adr-0001-pure-in-memory-functional-reference.md)
- **Normalized relational persistence:** [ADR-0002](../decisions/adr-0002-normalized-relational-persistence.md)
- **Canonical request fingerprint for idempotence:** [ADR-0003](../decisions/adr-0003-canonical-request-fingerprint.md)
- **Machine-readable interface and data contracts:** [ADR-0004](../decisions/adr-0004-machine-readable-interface-contracts.md)
- **Gateway edge authentication and authorization:** [ADR-0005](../decisions/adr-0005-gateway-edge-authentication.md)
- **Single-stream ordered event delivery:** [ADR-0006](../decisions/adr-0006-single-stream-ordered-event-delivery.md)
- **External adapter failure semantics:** [ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)
- **Tracking view, catalogue placement, and lapse sweep:** [ADR-0008](../decisions/adr-0008-tracking-view-and-catalogue-placement.md)
- **Weight tolerance computation, pre-opening refusal, and escalations:** [ADR-0009](../decisions/adr-0009-weight-tolerance-and-escalation-handling.md)
- **Deterministic attested computations:** [ADR-0010](../decisions/adr-0010-deterministic-attested-computations.md)
- **Shop time zone, DST, and UTC wire format:** [ADR-0011](../decisions/adr-0011-shop-time-zone-and-wire-timestamps.md)

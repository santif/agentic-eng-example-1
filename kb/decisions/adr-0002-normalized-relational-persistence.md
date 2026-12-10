---
type: Architecture Decision
title: "ADR-0002 Normalized relational persistence without JSON state columns"
description: "Persist every production aggregate in normalized PostgreSQL tables per bounded context with typed columns, stage constraints, and zero JSON state columns."
tags: [ordering, billing, shipping, notifications, decision, persistence]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-id: ADR-0002
---

# Context

Document-blob persistence (`json`/`jsonb`) defers schema integrity to application decoders, obscures stage-level nullability invariants, complicates relational migrations, and creates ambiguity between domain types and stored state.

# Decision

Isolate each bounded context into its own PostgreSQL schema (`ordering`, `billing`, `shipping`, `notifications`) using strictly normalized relational tables with zero `json` or `jsonb` columns for domain state. Represent optional stage fields with stage-guarded `CHECK` constraints, collections as ordered child tables with `position`, sum types as discriminated columns, and uniqueness rules as `UNIQUE` constraints. Permit serialized JSON solely in `outbox.payload text` as an immutable wire message in transit. Specify normative schema invariants declaratively in `contracts/data/<context>.yaml`.

# Consequences

- PostgreSQL enforces stage, sum-type, and uniqueness invariants independently of application bugs.
- Every context schema remains independently portable to a dedicated database instance.
- Forward-only SQL migrations remain inspectable and verifiable automatically against zero-JSON policy checks.

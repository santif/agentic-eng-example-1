---
type: Design Guide
title: "Data model standards"
description: "This guide specifies the normative relational persistence rules, stage constraints, bookkeeping tables, and canonical request fingerprinting for all production schemas."
tags: [ordering, billing, shipping, notifications, design, persistence]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
---

# Overview

Production persistence uses PostgreSQL with **one schema per bounded context** (`ordering`, `billing`, `shipping`, `notifications`) plus `public.schema_migrations` ([ADR-0002](../decisions/adr-0002-normalized-relational-persistence.md)). No context ever reads or writes another context's schema. Normative per-context table and column specifications live in `contracts/data/<context>.yaml`.

# Zero `json`/`jsonb` rule

Domain state tables must contain **zero `json` or `jsonb` columns**:

- Every aggregate datum has its own typed column (`text`, `integer`, `bigint`, `boolean`, `date`, `timestamptz`). Money is stored as whole cents (`bigint`/`integer`); weights as whole grams; counts as whole pieces.
- The sole serialized JSON column permitted in any schema is `outbox.payload text`, which stores an immutable wire message in transit rather than queryable aggregate state.
- Automated verification rejects any migration containing `json` or `jsonb` column types.

# Structural mapping rules

1. **Aggregate root table:** Keyed by permanent domain identifier (`order_number`, `code`), carrying `version integer not null` for optimistic locking (`UPDATE ... WHERE version = $n`, asserting exactly 1 row affected) and `stage text not null CHECK (stage IN (...))`.
2. **Stage-guarded nullability:** Columns present only in certain lifecycle stages are nullable with explicit table-level `CHECK` constraints enforcing that required columns are `NOT NULL` in those stages and `NULL` in earlier stages.
3. **Ordered child collections:** Collections (`order_lines`, `order_history`, `refunds`, `payment_attempts`, `shipment_lines`, `waiting_news`) live in dedicated child tables with foreign keys and an explicit `position integer not null` column.
4. **Discriminated sum types:** Value choices such as [quantity](../concepts/quantity.md) flatten into a discriminator column (`selling_method` / `quantity_unit`) paired with nullable payload columns (`grams`, `pieces`) guarded by a mutual-exclusion `CHECK` constraint.
5. **Context-wide uniqueness:** Business uniqueness rules (such as globally unique [tracking numbers](../concepts/tracking-number.md) in [BR-SHP-010](../rules/br-shp-010-tracking-number-permanence.md) and catalogue [product codes](../concepts/product-code.md) in [BR-ORD-025](../rules/br-ord-025-product-code-catalogue-registry.md)) are enforced by PostgreSQL `UNIQUE` constraints; violations surface as `CommitError::Conflict`.

# Standard bookkeeping tables (`kit/rust/pgkit`)

Every context that handles commands, events, or outbox announcements includes the uniform `pgkit` bookkeeping tables:

| Table | Purpose | Present in |
| :---- | :---- | :---- |
| `requests (requester, identifier, kind, fingerprint, subject, outcome, reference, recorded_at)` | Idempotence journal for [BR-GEN-001](../rules/br-gen-001-repeated-requests.md). Stores SHA-256 `fingerprint` of canonical request details plus outcome tag and lookup reference ([ADR-0003](../decisions/adr-0003-canonical-request-fingerprint.md)). | `ordering`, `billing`, `shipping` |
| `handled_events (event_id, handled_at)` | Processed event deduplication for [FR-GEN-008](../requirements/general.md#contexts-and-announcements). | `ordering`, `billing`, `shipping`, `notifications` |
| `outbox (position, id, topic, key, payload, recorded_at, published_at)` | Transactional event outbox published in `position` order ([FR-GEN-007](../requirements/general.md#contexts-and-announcements)). | `ordering`, `billing`, `shipping` |
| `escalations (...)` | Persistent record of rule-refused reaction escalations, recorded once per case alongside a warning log ([ADR-0009](../decisions/adr-0009-weight-tolerance-and-escalation-handling.md)). | `billing`, `shipping` |

# Migrations and queries

- Migrations live in `services/migrations/<context>/NNNN_<name>.sql` and are applied forward-only by `migrator` under an exclusive lock on `public.schema_migrations`.
- Each applied migration records its SHA-256 checksum; mutating an already-applied migration causes `migrator` to fail immediately.
- Store modules write explicit column-list SQL using `sqlx::query_as` with runtime checking (no ORM, no compile-time database connection required). Row-to-domain conversion errors return a typed `StoreError` naming the offending field and never panic.

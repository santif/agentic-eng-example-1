---
type: Architecture Decision
title: "ADR-0003 Canonical SHA-256 request fingerprint for idempotence"
description: "Enforce BR-GEN-001 request equality by storing a SHA-256 fingerprint of canonical request details alongside outcome metadata rather than raw JSON bodies."
tags: [ordering, billing, shipping, decision, idempotence, persistence]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-11T13:40:00Z" }
x-spec-id: ADR-0003
---

# Context

[BR-GEN-001](../rules/br-gen-001-repeated-requests.md) requires distinguishing identical repeated requests (returning the recorded outcome) from conflicting requests reusing the same [request identifier](../concepts/request-identifier.md) (`409 request-identifier-conflict`). Storing raw JSON request payloads would violate [ADR-0002](adr-0002-normalized-relational-persistence.md) and couple equality to incidental JSON key ordering or whitespace.

# Decision

Compute a deterministic SHA-256 hex `fingerprint` over the canonical domain representation of every idempotent command's request details in `services/crates/<context>-application`. The canonical representation preserves list order wherever element position affects domain outcomes — specifically order `lines` in [UC-001](../use-cases/uc-001-place-an-order.md), because [BR-ORD-012](../rules/br-ord-012-line-amounts.md) breaks equal largest-remainder cent ties by ordinal position — and sorts only order-insensitive collections (such as picking-result entries keyed by product code in [UC-006](../use-cases/uc-006-pick-a-shipment.md)). Store `(requester, identifier, kind, fingerprint, subject, outcome, reference, recorded_at)` in the context's `requests` table and rebuild responses from stored domain rows on identical retries.

# Consequences

- Idempotence checking requires zero JSON columns across both the optimistic-revision in-memory test stores and production PostgreSQL tables.
- Semantically identical requests with differing JSON whitespace (or omitted vs `null` optional fields) produce identical fingerprints, while reordering lines in [UC-001](../use-cases/uc-001-place-an-order.md) is rightly treated as a distinct request (`409 request-identifier-conflict`).
- Reordering product entries in [UC-006](../use-cases/uc-006-pick-a-shipment.md) produces an identical fingerprint because line lookup is keyed by product code.

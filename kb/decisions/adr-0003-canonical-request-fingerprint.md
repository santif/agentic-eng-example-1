---
type: Architecture Decision
title: "ADR-0003 Canonical SHA-256 request fingerprint for idempotence"
description: "Enforce BR-GEN-001 request equality by storing a SHA-256 fingerprint of canonical request details alongside outcome metadata rather than raw JSON bodies."
tags: [ordering, billing, shipping, decision, idempotence, persistence]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-id: ADR-0003
---

# Context

[BR-GEN-001](../rules/br-gen-001-repeated-requests.md) requires distinguishing identical repeated requests (returning the recorded outcome) from conflicting requests reusing the same [request identifier](../concepts/request-identifier.md) (`409 request-identifier-conflict`). Storing raw JSON request payloads would violate [ADR-0002](adr-0002-normalized-relational-persistence.md) and couple equality to incidental JSON key ordering or whitespace.

# Decision

Compute a deterministic SHA-256 hex `fingerprint` over the canonical domain representation of every idempotent command's request details (sorted line lists, normalized codes, exact integer amounts/quantities) in both `design/` and `services/`. Store `(requester, identifier, kind, fingerprint, subject, outcome, reference, recorded_at)` in the context's `requests` table and rebuild responses from stored domain rows on identical retries.

# Consequences

- Idempotence checking requires zero JSON columns and behaves identically in Gleam and Rust.
- Semantically identical requests with differing JSON whitespace or line order produce identical fingerprints.
- Conflicting retries fail deterministically with `409 request-identifier-conflict`.

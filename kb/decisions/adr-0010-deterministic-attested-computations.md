---
type: Architecture Decision
title: "ADR-0010 Production Rust runtime for deterministic OKF Attested Computations"
description: "Use the production Rust build as the runtime for deterministic OKF v0.3 Attested Computations across rules, Hurl scenarios, and process-control races, keeping AI acceptance testing separate."
tags: [ordering, billing, shipping, notifications, decision, attestation]
status: draft
generated: { by: "claude-code/claude-opus-5-5", at: "2026-12-10T23:04:36Z" }
x-spec-id: ADR-0010
---

# Context

OKF v0.3 (§10) defines *Attested Computations* where an executor runs a sanctioned computation against a declared runtime, emits a receipt outside the knowledge bundle, and a **deterministic, non-LLM attester** verifies receipt binding and output equality. We want production Rust execution to validate specifications in `kb/` while strictly honoring OKF §10 determinism.

Recording each passing verification as a `verified` entry inside the attested documents makes every branch rewrite the same lines in all of them, so any two concurrent branches conflict on every attested document. The entry also proves little: it names no commit, and nothing checks that the verification ran.

# Decision

Map the production Rust build as the `runtime` for three deterministic computation families in `kb/computations/`:

1. **Rule computations (`rules/`):** Deterministic Rust executor binary linked directly to `<context>-domain` crates verifying every boundary row in `# Examples` of `kb/rules/*.md`.
2. **Scenario computations (`scenarios/`):** Deterministic Hurl suites (`tests/e2e/**/*.hurl`) executing through gateways against the live stack using `ops` frozen clock (`"stopped": true`), `GET /settled`, `GET /events`, `payment-provider-sim`, and Mailpit.
3. **Race and fault computations (`races/`):** Deterministic scripts (`tests/races/*.sh`) using container pause/kill/network controls to verify cross-context convergence ([FR-GEN-009](../requirements/general.md#contexts-and-announcements)) and redelivery guarantees.

Machine verification status comes from CI, never from the bundle. For every change, CI runs all three families on the exact commit under review, requires `specctl attest verify --strict-commit` to accept every receipt, and publishes the receipts as a build artifact outside `kb/`. A change merges only while up to date with its target branch, so the attested content is the merged content.

`verified` entries in `kb/` record human sign-offs only (`verified: { by: "human:<id>", at: "..." }`), and `specctl profile check` refuses any other actor. Promoting `status: stable` always requires one. Plain-language Gherkin acceptance tests run by an AI operator (`tests/acceptance/`) remain strictly outside the attestation chain.

# Consequences

- Every verified rule, scenario, and distributed race is backed by reproducible production computation receipts.
- Concurrent branches never conflict over verification metadata; in exchange, the bundle alone no longer shows which documents are machine-verified.
- Every change pays for a full live-stack run in CI.
- Substantive edits to `kb/` refresh `generated.at`, automatically invalidating stale human sign-offs until re-reviewed.
- No LLM ever acts as an OKF attester.

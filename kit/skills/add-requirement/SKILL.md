---
name: add-requirement
description: "Internal multi-layer specification-to-attestation track orchestrated via flow (or explicit /add-requirement) for new business requirements, domain behavior or contract changes, and feature deprecations/retirements across <kb_root>/, <contracts_root>/, <services_root>/, <tests_root>/, and <kb_root>/computations/ with human checkpoints. Do not use for implementation-only bugfixes (use fix-bug), behavior-preserving refactors (use safe-refactor), PR/CI tasks, or releases."
---

# Add Requirement

Orchestrate a business requirement, behavior change, or feature deprecation
from discovery to verified delivery using the repository's phase-specialist
skills, without ad-hoc edits outside the skill chain.

## Entry Contract

- Selected by `flow` when a request adds, modifies, or retires domain behavior,
  business rules, or wire/data contracts across layers (or invoked directly via
  `/add-requirement`).
- **Not for:** defects where `<kb_root>/` and `<contracts_root>/` are already
  accurate (`fix-bug`), structural code cleanups (`safe-refactor`), or PR/CI/release
  operations (`open-pr`, `review-pr`, `triage-ci`, `release`).

## Bootstrap

Read before starting:

- `project.toml` — bounded contexts, short codes, topic tags, root paths, and purity guards.
- `AGENTS.md` — workspace layout, build commands, and repository rules.
- `<kb_root>/index.md` and `<kb_root>/CONVENTIONS.md` — bundle structure and identifier conventions.

## Phase Chain and Checkpoints

Execute phases strictly in order. Never skip a phase gate.

**Three human checkpoints are ALWAYS MANDATORY** — stop and wait for explicit
human approval at each one (even for additive or non-breaking changes):

1. **Checkpoint 1 — After Phase 0 (`assess-impact`):** before editing any file.
2. **Checkpoint 2 — After Phase 1 (Knowledge Bundle):** after `okf check` and
   `profile check` pass, before editing contracts or services.
3. **Checkpoint 3 — Before Final Commit (in Phase 4):** after `attest`
   preparation, `e2e`, `check-drift`, and `review-change` pass, before
   committing changes and running clean-tree attestation.

At each checkpoint, report which skill performed each step/change, any gaps
observed, and open decisions before continuing.

### Phase 0 — Impact Analysis (read-only)

> **Unified router handoff (zero double-gating):** If `flow` already executed
> `assess-impact` and obtained explicit human approval on the bounded impact
> plan in the current session, treat **Checkpoint 1 as satisfied** and proceed
> directly to **Phase 1**.

1. Otherwise, run `assess-impact` (full slice mode) to classify the change,
   locate affected bounded contexts and specification IDs via `specctl trace`,
   and draft a bounded impact plan listing exact files and skills to invoke.
2. **MANDATORY CHECKPOINT 1:** Stop before modifying any file. Present the
   bounded impact map, scope assumptions, and skill chain, and wait for human
   confirmation.

### Phase 1 — Knowledge Bundle (`<kb_root>/`)

Invoke only the KB skills needed by the impact map:

- `define-context` — if adding a bounded context or changing context boundaries.
- `record-decision` — if an architectural trade-off or invariant needs an ADR or design guide update.
- `model-concept` — for new or changed `Noun Concept` documents.
- `write-rule` — for new or updated atomic `Business Rule` documents with boundary `# Examples`.
- `model-operation` — for `Use Case`, `Reaction Catalog`, `Event Catalog`, and `Requirement Set` updates (closing bidirectional traceability).

Whenever any KB skill edits an existing KB document and refreshes
`generated.at`, it MUST strip stale `verified:` entries (`verified.at <=
generated.at`) and reset `status: stable` to `status: draft` if no valid
`human:` stamp remains.

**Gate:**

```sh
cargo run --quiet --package specctl -- okf check
cargo run --quiet --package specctl -- profile check
```

**MANDATORY CHECKPOINT 2:** Stop after the KB gate passes. Present every KB
change grouped by skill and wait for human confirmation before modifying
contracts or services.

### Phase 2 — Contracts and Fixtures (`<contracts_root>/`, `<tests_root>/fixtures/`)

- Run `sync-contracts` to update HTTP OpenAPI specs, event JSON Schemas,
  `refusals.yaml`, `edge.yaml`, relational data contracts, golden samples, and
  shared test fixtures.

**Gate:**

```sh
cargo run --quiet --package specctl -- contracts check
```

### Phase 3 — Domain, Service, and Portal Implementation (`<services_root>/`, `<web_root>/`)

- If a reusable project-agnostic Rust/tool primitive is required first, run `add-building-block`; if a reusable TypeScript design-system token or `shadcn/ui` primitive is required first, run `build-ui-kit`.
- Run `design-domain` to model or evolve pure DMMF types, invariants, synchronous `decide` functions, `@implements` headers, and domain `# Examples` unit tests in `<services_root>/crates/<context>-domain/`.
- Run `implement-service` to wire application ports and workflows, forward-only SQL migrations and persistence/event adapters, HTTP presentation and gateway/BFF policy, binaries/compose/env docs, and fast zero-container in-memory + golden-sample tests.
- Run `implement-adapter` if real external I/O adapters (HTTP client, SMTP, Redis, JetStream, scheduler) are added or modified.
- When `<web_root>/` is active and portal UI behavior is affected, run `implement-ui-feature` to author/update co-located pure business/UX Gherkin `.feature` specs (`# Design: ...`, zero persistent `*.steps.*` files), fast deterministic `createContractTestServer` + `vitest-axe` `*.test.ts(x)` suites, and `<DesignSystemProvider>`-scoped components (`// @implements ...`).

**Gate:**

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
cargo run --quiet --package specctl -- contracts check
cargo run --quiet --package specctl -- trace
cargo run --quiet --package specctl -- invariants
make web-check
```

### Phase 4 — Verification, Review, and Attestation

1. **Prepare attestation (`attest` — preparation only, no commit yet):** bind
   every new or updated `# Examples` row in the deterministic rule executor,
   update/add `<kb_root>/computations/*.md` (stripping stale `verified:`
   entries when refreshing `generated.at`), and verify rules locally against a
   temporary receipts directory.
2. **End-to-end and race verification (`e2e`):** update or extend Hurl
   scenarios (and deterministic race scripts when fault or ordering semantics
   change) and execute them against the local stack.
3. **Real-browser portal & stakeholder Gherkin verification (`acceptance-test` — strictly outside OKF §10 attestation):**
   - **Mandatory `portal-browser` verification** whenever `<web_root>/apps/<portal>/` UI slices or `.feature` files were added or modified: run an independent fresh-context read-only Verifier Agent against `make up`, emit `target/evidence/<run-id>/`, and validate with `cargo run --quiet --package specctl -- evidence verify target/evidence/<run-id> --check-tree`.
   - **Optional `cross-actor-journey` run** on `<tests_root>/acceptance/features/*.feature` when stakeholder-level end-to-end journey validation is requested.
4. **Cross-layer drift audit (`check-drift`):** audit alignment across all
   layers and remediate any genuine divergence (re-running affected checks and
   updating `attest` preparation if rules or examples changed).
5. **Pre-commit multi-layer review (`review-change`):** run the final pre-merge
   checklist and full Definition of Done gate (`make check`, including
   `specctl check`).
6. **MANDATORY CHECKPOINT 3 (before final commit):** Stop before committing.
   Present the complete diff summary grouped by skill, verification results,
   and any observed skill gaps, and wait for human approval.
7. **Final commit and clean-tree attestation (`attest` finalization):** only
   after Checkpoint 3 approval:
   - Commit the clean changes.
   - When Docker is available locally, run full clean-tree attestation
     (`rm -rf target/receipts && make up && make attest-all && make down`),
     verifying every receipt against `HEAD` and tearing down containers cleanly.
     When Docker is unavailable locally, run `make attest-rules` locally and
     verify the full live `attestations` job in remote CI.
8. **Optional human verification (`okf-verify`):** when a human reviewer is
   ready to sign off `human:<id>` and promote reviewed documents to
   `status: stable`. Because promoting `status: draft` -> `status: stable` on
   any attested subject or computation updates SHA-256 hashes and advances
   `HEAD`, commit the approved `okf-verify` stamps + `<kb_root>/log.md` and
   refresh clean-tree attestation receipts (`rm -rf target/receipts && make up && make attest-all && make down`,
   or `make attest-rules` + remote CI `attestations` without local Docker).

## Deprecation and Retirement Mode

When `flow` routes a feature, endpoint, event, reaction, or rule retirement here,
follow the same 4 phases and 3 human checkpoints with closed-world cleanup:

1. **Phase 0 (`assess-impact`):** Enumerate every inbound and outbound reference
   in `target/traceability.json` and across markdown/feature links (`contexts/`,
   `concepts/`, `overview/`, rules, operations, requirement tables,
   OpenAPI/external/edge routes, event producers/consumers, golden samples,
   `@implements` headers, rule-executor bindings, E2E/race computations, and
   `<tests_root>/acceptance/features/*.feature` `# Design:` headers).
2. **Phase 1 (`<kb_root>/`):** Mark superseded ADRs `status: deprecated` with
   `superseded_by`, update `<kb_root>/{contexts,concepts,overview}/*.md` so zero
   dangling links remain, retire or re-scope any downstream `Business Rule` left
   with zero operations in `# Applies in`, and update `# Rules applied`,
   `Requirement Set` tables, directory `index.md` files, and `<kb_root>/log.md`
   (stripping stale `verified:` entries whenever refreshing `generated.at`).
3. **Phase 2 (`sync-contracts`):** Remove retired routes from OpenAPI,
   `<contracts_root>/external/`, and `edge.yaml`, update `refusals.yaml` / event
   schemas / `data/<context>.yaml`, and delete obsolete payloads from
   `<contracts_root>/samples/manifest.json` and `<tests_root>/fixtures/`.
4. **Phases 3–4 (`design-domain` -> `implement-service` -> `implement-ui-feature` -> `attest` -> `e2e` -> `check-drift` -> `review-change`):**
   Remove retired domain/application/presentation code and `@implements` tags,
   remove retired portal Gherkin `.feature` slices, `*.test.ts(x)` contract suites,
   and `<web_root>/` `@implements` modules when `<web_root>/` is active, use
   **new forward-only SQL migrations** if retiring database columns/tables (never edit historical migrations), update
   the deterministic rule executor, `<kb_root>/computations/`, `<tests_root>/e2e/`,
   `<tests_root>/races/`, and `<tests_root>/acceptance/features/*.feature`
   (`# Design:` headers and retired scenarios), and verify zero dangling IDs via
   `make check`.

## Completion Criteria

- Every touched layer passed its own gate and was modified through its owning skill.
- `make check` and `specctl check` exit `0` with zero errors.
- No manual edits sit outside the skill chain, and no domain vocabulary leaked into `<kit_root>/`.

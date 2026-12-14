---
name: safe-refactor
description: "Behavior- and contract-preserving structural refactoring track orchestrated via flow (or explicit /safe-refactor): reorganize crates/modules, harden in-memory or golden-sample test harnesses, remove dead code, or coordinate toolkit extraction while keeping business rules, wire contracts, and traceability invariants intact. Escalates to add-requirement on any semantic domain change."
---

# Safe Refactor

Restructure code, tests, tooling, or architectural plumbing with zero unintended
change to business behavior or external wire contracts.

## Entry Contract

- Selected by `flow` for structural cleanups, module/crate reorganization, test
  harness strengthening, or dead-code removal where business semantics stay
  identical.
- **Delegation & escalation boundaries:**
  - Any change to business rules, `# Examples` rows, refusal codes/priorities,
    HTTP OpenAPI specs, or Event JSON Schemas -> **stop and escalate to
    `add-requirement`**.
  - Extracting or modifying reusable assets under `<kit_root>/` -> execute via
    `add-building-block` (or `build-ui-kit` for `<kit_root>/typescript/`) so
    self-contained manifests and `specctl extract-check` purity are enforced.
  - Restructuring portal slices under `<web_root>/` without changing business
    behavior -> execute via `implement-ui-feature` keeping pure `.feature` UX
    specifications, `# Design:` <-> `@implements` traceability, deterministic
    `createContractTestServer` + `axe` `*.test.ts(x)` floors, and zero `*.steps.*`
    files intact (and re-verify affected portal flows via `acceptance-test` in
    `portal-browser` mode when routing or interactive structure changes).
  - Updating architectural decisions or technical design guides (`<kb_root>/decisions/`,
    `<kb_root>/design/`) -> execute via `record-decision`.

## Procedure

1. **Lock scope and invariants (read-only + 1 Checkpoint):**
   - > **Unified router handoff (zero double-gating):** If `flow` already
     > executed `assess-impact` (focused mode), presented the bounded refactor
     > plan and preserved invariants, and received explicit human approval in
     > this session, treat this **Scope Checkpoint as satisfied** and proceed
     > directly to Step 2.
   - Otherwise, run `assess-impact` (focused blast-radius mode), list exact
     crates/files to change, and state the preserved invariants: business docs in
     `<kb_root>/`, wire schemas and `samples/manifest.json` in
     `<contracts_root>/`, and all rule `# Examples` bindings.
   - **MANDATORY SCOPE CHECKPOINT:** Present the bounded refactor plan and wait
     for human confirmation before moving or deleting files.
2. **Execute refactor incrementally while preserving boundaries:**
   - Maintain strict Cargo layer isolation (`domain` pure/synchronous without
     `serde`/`async`/I/O; `application` free of drivers/HTTP/`serde`; `infra`
     and `presentation` isolated; zero cross-context crate imports).
   - Carry `//! @implements ...` / `// @implements ...` headers onto every split,
     renamed, or relocated module so `specctl trace` never loses coverage.
   - Never rewrite already-applied SQL migrations.
   - When refactoring test suites or in-memory harnesses, verify that test
     assertions still fail under real mutations (no tautological assertions or
     commented-out tests).
3. **Audit alignment and close DoD:**
   - If multiple layers, ADRs, or design guides were touched, run `check-drift`
     to confirm zero cross-layer divergence.
   - Run `review-change` to verify the complete Definition of Done gate.

## Verification Gate

```sh
make check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo check --workspace --all-targets --locked
```

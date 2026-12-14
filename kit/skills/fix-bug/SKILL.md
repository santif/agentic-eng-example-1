---
name: fix-bug
description: "Short-track implementation defect workflow orchestrated via flow (or explicit /fix-bug) when <kb_root>/ business specifications and <contracts_root>/ schemas are already accurate: verify spec truth, reproduce with a failing regression test at the lowest owning layer, fix root cause, and pass review-change. Escalates to add-requirement if any business specification or wire contract must change."
---

# Fix Bug

Resolve an implementation, persistence, adapter, or test defect without ceremony
bloat when the Knowledge Bundle (`<kb_root>/`) and machine-readable contracts
(`<contracts_root>/`) already define the right behavior.

## Entry Contract

- Selected by `flow` when observed behavior diverges from an already-accurate
  specification or contract (or handed off from `triage-ci`).
- **Hard escalation rule:** Never mutate business documents under `<kb_root>/`
  (`contexts/`, `concepts/`, `rules/`, `use-cases/`, `reactions/`, `events/`,
  `requirements/`), schemas under `<contracts_root>/`, or pure Gherkin business
  expectations in `.feature` files to make buggy code pass. If the specification
  or contract itself is wrong, ambiguous, or incomplete, **stop immediately**
  and re-route to `add-requirement`.

## Procedure

1. **Confirm specification truth and blast radius (read-only):**
   - If `flow` has not yet run `assess-impact` (focused mode), query
     `specctl trace` (`target/traceability.json`) and read the governing KB
     rules/operations and contract schemas for the affected slice.
   - Verify the exact expected behavior, boundary values, and refusal priority
     order from `<kb_root>/` and `<contracts_root>/`.
   - If the fix spans multiple bounded contexts, requires a forward-only SQL
     migration, or alters external adapter retry/locking behavior, confirm the
     root-cause diagnosis and scope with the human before editing.
2. **Reproduce with a failing regression test (Red):**
   - Add or extend a deterministic test at the **lowest layer that owns the
     defect** and confirm it fails before applying the fix:
     - Pure invariant, calculation, or stage transition -> `<context>-domain` unit test.
     - Workflow idempotence, port orchestration, SQL mapping, DTO projection, or
       HTTP refusal priority -> `<context>-application` test or fast
       zero-container in-memory / golden-sample integration test.
     - External I/O transport, container startup, or multi-process race ->
       adapter mock test and/or live scenario via `e2e`.
     - Portal macro-component, navigation, or refusal rendering under `<web_root>/` ->
       failing `*.test.ts(x)` contract/a11y regression test (`createContractTestServer` +
       `withContractTest` + `expectNoAxeViolations`, zero `*.steps.*` files) backed by
       `<contracts_root>/samples/` via `implement-ui-feature`.
     - Project-agnostic `<kit_root>/` crate, TypeScript UI primitive (`build-ui-kit`),
       or `specctl` validator -> synthetic unit test inside `<kit_root>/`
       (following `add-building-block` / `build-ui-kit` purity rules).
3. **Apply the root-cause fix at the owning layer (Green):**
   - Load and obey the layer invariants of the owning specialist skill
     (`design-domain`, `implement-service`, `implement-adapter`,
     `implement-ui-feature`, `build-ui-kit`, or `add-building-block`).
   - Keep `//! @implements ...` / `// @implements ...` headers accurate on every touched module.
   - If persistence tables or constraints need correction, add a **new
     forward-only SQL migration** `NNNN_<description>.sql` (never edit an
     already-applied migration).
4. **Run local Definition of Done (`review-change`):**
   - Execute `review-change` to verify formatting, `clippy --all-features -D warnings`,
     full workspace tests, and `specctl check`.
   - If `<web_root>/` interactive portal flows were affected, run independent
     real-browser verification via `acceptance-test` (`portal-browser` mode) and
     validate receipts via `specctl evidence verify --check-tree`.
   - If live-stack containers, migrations, or race scripts were affected, run
     `e2e` (and clean-tree `attest` verification once committed).

## Verification Gate

```sh
make check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo check --workspace --all-targets --locked
```

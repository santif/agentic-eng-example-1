---
name: attest
description: "Phase-4 deterministic OKF §10 attestation specialist (invoked via flow -> add-requirement, triage-ci, or release, or explicit /attest): bind every rule Examples row in the deterministic rule executor, author or update <kb_root>/computations/ac-*.md, and emit/verify clean-tree SHA-256 receipts in target/receipts/ via specctl attest. Strictly machine attestation only — never stamps human verified entries (okf-verify) and never triggers directly on CI failures before triage-ci."
---

# Deterministic Attestation (OKF §10)

Maintain and execute the deterministic, non-LLM attestation chain using
`specctl attest`.

## Entry Contract

- Invoked in `add-requirement` Phase 4 (Part A before commit; Part B on clean
  commit), during `release` clean-tree receipt verification, or when `triage-ci`
  isolates an attestation binding mismatch.
- **Governance boundary:** emits machine receipts outside `<kb_root>/` only;
  never fabricates `verified: { by: "human:..." }` (`okf-verify`) and never
  mixes with `acceptance-test`.

## Invariants

- **Non-LLM attester:** Only `specctl attest verify` validates receipts. It
  never edits the bundle: receipts and CI report machine verification, and
  `verified:` entries record human sign-offs only (`okf-verify`).
- **Receipts live outside `<kb_root>/`:** Default path is `target/receipts/`
  (gitignored).
- **Exact row binding:** For every `Business Rule` referenced by a `rule`
  computation, the rule executor MUST hardcode each canonical `# Examples` row
  string literal (`example_row`) and SHA-256 (`example_row_sha256`) alongside
  its production domain assertions — NEVER read `<kb_root>/` at runtime.
- **Stable runtime artifacts:** Rule computations bind source directories and
  manifests of the executor and all its internal workspace dependencies plus
  `Cargo.toml` and `Cargo.lock` (never volatile `target/debug/` binaries).
  Scenario and race computations bind their test scripts, `compose.yaml`, and
  `Runtime images: compose`.
- **Clean tree enforcement:** `specctl attest verify` rejects any receipt
  generated with `git_dirty = true`.
- **Stale sign-off hygiene:** Whenever editing an existing computation document
  and refreshing `generated.at`, remove stale `verified:` entries
  (`verified.at <= generated.at`) and reset `status: stable` to `status: draft`
  if no valid `human:` stamp remains; otherwise `okf check` fails.

## Procedure

### Part A — Preparation (before `e2e`, `check-drift`, `review-change`, and commit)

1. **Update the deterministic rule executor (`<services_root>/bins/` rule-executor binary):**
   - Add or update `r.row(<n>, "<canonical # Examples row>", || { ... })` for every new or edited `# Examples` row, calling the real production `<context>-domain` crate functions.
   - Keep `//! @implements ADR-..., BR-...` updated on every executor module.
2. **Update or create `<kb_root>/computations/ac-<kind>-<name>.md`:**
   - Set `type: Attested Computation`, `x-spec-id: AC-<KIND>-<NAME>`, `x-spec-computation-kind` (`rule`, `scenario`, or `race`), canonical frontmatter, `# Specification` (relative links to subjects), `# Parameters`, `# Runtime` (`Runtime artifact:` / `Runtime images: compose` + fenced shell command), and `# Verification` (`Exit code`, `Expect json field` / `Expect stdout contains`).
   - If modifying an existing computation document, refresh `generated.at` and remove stale `verified:` entries (`verified.at <= generated.at`; reset `status: stable` to `draft` if no valid `human:` stamp remains).
   - Update `<kb_root>/computations/index.md` and `<kb_root>/log.md`.
3. **Verify rules locally:**

```sh
cargo run --quiet --package specctl -- attest run --kind rule --receipts-dir target/tmp-check-receipts
rm -rf target/tmp-check-receipts
```

Stop here when invoked inside `add-requirement` Phase 4 step 1 so `e2e`,
`check-drift`, `review-change`, and the pre-commit checkpoint run before
committing.

### Part B — Finalization (after `e2e`, `check-drift`, `review-change`, and final commit)

4. **Run full attestation on the committed changes:**

```sh
# Ensure working tree is clean (`git status -s` empty). When Docker is available locally:
rm -rf target/receipts
make up
make attest-all
make down
```

If Docker is unavailable locally, run `make attest-rules` locally and verify the
full `attestations` job on the pushed commit in remote CI. Receipts stay in
`target/receipts/`; there is nothing to commit afterwards.

## Verification Gate

```sh
# With local Docker (after make attest-all):
cargo run --quiet --package specctl -- attest verify --strict-commit
# Without local Docker (after make attest-rules; verify full `attestations` job in remote CI):
cargo run --quiet --package specctl -- attest verify --kind rule --strict-commit
cargo run --quiet --package specctl -- okf status
```

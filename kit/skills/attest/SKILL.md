---
name: attest
description: >-
  Author or update OKF v0.3 Attested Computations under kb/computations/, bind
  every rule # Examples row in the deterministic rule executor, run sanctioned
  computations to emit receipts outside kb/, verify clean-tree receipts, and
  record process:specctl-attester stamps. Use whenever rules, scenarios, or
  races are added or modified.
---

# Deterministic Attestation (OKF §10)

Maintain and execute the deterministic, non-LLM attestation chain using
`specctl attest`.

## Invariants

- **Non-LLM attester:** Only `specctl attest verify` validates receipts and
  stamps `verified: { by: "process:specctl-attester", at: "..." }`. It NEVER
  sets `status: stable` (human promotion requires `okf-verify`).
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
- **Strict stamp scope:** `--stamp` stamps a `Business Rule` only if 100% of
  its `# Examples` rows executed, matched row text/hash, and passed; for
  `scenario` and `race` computations it stamps ONLY the computation document.

## Procedure

1. **Update the deterministic rule executor (`services/bins/rule-executor/`):**
   - Add or update `r.row(<n>, "<canonical # Examples row>", || { ... })` for every new or edited `# Examples` row, calling the real production `<context>-domain` crate functions.
   - Keep `//! @implements ADR-..., BR-...` updated on every executor module.
2. **Update or create `<kb_root>/computations/ac-<kind>-<name>.md`:**
   - Set `type: Attested Computation`, `x-spec-id: AC-<KIND>-<NAME>`, `x-spec-computation-kind` (`rule`, `scenario`, or `race`), canonical frontmatter, `# Specification` (relative links to subjects), `# Parameters`, `# Runtime` (`Runtime artifact:` / `Runtime images: compose` + fenced shell command), and `# Verification` (`Exit code`, `Expect json field` / `Expect stdout contains`).
   - Update `<kb_root>/computations/index.md` and `<kb_root>/log.md`.
3. **Verify rules locally before committing:**

```sh
cargo run --quiet --package specctl -- attest run --kind rule --receipts-dir target/tmp-check-receipts
rm -rf target/tmp-check-receipts
```

4. **Commit clean changes, then run full attestation and stamping:**

```sh
# Ensure working tree is clean (`git status -s` empty) and live stack is up (`make up`) for scenarios/races:
rm -rf target/receipts
make attest-all
cargo run --quiet --package specctl -- attest verify --strict-commit --stamp
```

5. **Commit renewed stamps and regenerate final receipts on `HEAD`:**
   - If `--stamp` updated `verified:` timestamps in `<kb_root>/`, commit those stamps.
   - Immediately regenerate clean receipts bound to the final commit:

```sh
rm -rf target/receipts
make attest-all
cargo run --quiet --package specctl -- attest verify --strict-commit
```

## Verification Gate

```sh
cargo run --quiet --package specctl -- attest verify --strict-commit
cargo run --quiet --package specctl -- okf status
```

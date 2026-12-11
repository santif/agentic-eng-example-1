---
name: review-change
description: >-
  Run a final four-layer pre-merge review covering kb/, contracts/, services/,
  tests/, and kit/ purity, then execute the full Definition of Done gate
  (make check and specctl check). Use before committing or opening a pull
  request.
---

# Review Change

Execute the final pre-merge quality, security, traceability, and Definition of
Done review across all layers.

## Inputs to Read

- `git status -s` and `git diff --stat` (or `git diff <base>...HEAD`).
- `AGENTS.md` and `project.toml`.

## Four-Layer Review Checklist

1. **Knowledge Bundle (`<kb_root>/`):**
   - Pure declarative business language in business docs; technical details confined to `design/` and `decisions/`.
   - Every new/edited `Business Rule` has concrete boundary `# Examples` rows (no `TBD`).
   - Bidirectional `# Applies in` <-> `# Rules applied` and `FR-*` <-> `# Requirements` links are closed.
   - `generated.at` refreshed on modified docs; stale `verified:` entries (`verified.at <= generated.at`) removed (with `status: stable` demoted to `status: draft` if no valid `human:` stamp remains); no forged `human:` stamps or unauthorized `status: stable` promotions; `index.md` files and `log.md` updated.
2. **Contracts (`<contracts_root>/`):**
   - Strict OpenAPI 3.1 (`additionalProperties: false`), whole-second UTC timestamps, matching `refusals.yaml` and `edge.yaml`, zero `json`/`jsonb` domain columns in `data/*.yaml`, updated golden samples in `samples/manifest.json`.
3. **Rust Domain and Production Services (`<services_root>/`):**
   - Strict crate layer and bounded-context isolation; zero `unsafe` code; zero `serde`/`async`/I/O in `<context>-domain`.
   - Every module declares valid `@implements` IDs; every context-owned `Business Rule` is covered in `<context>-domain` `@implements` with unit tests covering every `# Examples` row; 100% of `contracts/samples/manifest.json` round-trips cleanly and fast in-memory multi-context tests pass.
   - Forward-only relational SQL migrations only (never mutating historical migrations); every `envcfg` variable documented; production Dockerfile stage excludes dev features and dev binaries.
4. **Verification, Attestation, and Kit Purity (`<tests_root>/`, `kit/`):**
   - Rule executor binds every `# Examples` row text & hash; receipts live outside `kb/` (`target/receipts/`) and pass `--strict-commit` with `git_dirty = false` after final commit.
   - `kit/` contains zero project vocabulary or workspace inheritance (`.workspace = true`).
   - No lingering paused containers, temp scratch files, or secrets in tracked files.

## Verification Gate (Definition of Done)

```sh
make check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo check --workspace --all-targets --locked
```

When live stack receipts were updated, also verify on a clean commit:

```sh
cargo run --quiet --package specctl -- attest verify --strict-commit
```

## Output

Report pass/fail per layer, exact commands run, any remaining caveats or
follow-up human sign-offs (`okf-verify`), and readiness to merge.

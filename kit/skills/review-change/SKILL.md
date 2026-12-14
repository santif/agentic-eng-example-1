---
name: review-change
description: "Local pre-commit and pre-PR four-layer Definition of Done gate (<kb_root>/, <contracts_root>/, <services_root>/, <tests_root>/, <web_root>/, and <kit_root>/ purity via make check and specctl check). Invoked at the end of mutating tracks (add-requirement, fix-bug, safe-refactor) or via flow. Do not confuse with review-pr (remote/branch adversarial PR review), open-pr (PR creation), or triage-ci (CI failure diagnosis)."
---

# Review Change

Execute the final local pre-commit / pre-PR quality, security, traceability, and
Definition of Done review across all layers.

## Entry Contract

- **Scope:** Local author Definition of Done gate on the current working tree or
  branch before committing and before `open-pr`.
- **Distinct from:** `check-drift` (deep cross-layer semantic audit and
  remediation), `review-pr` (read-only adversarial review of a PR diff without
  edits), `open-pr` (opening/updating a remote PR), and `triage-ci` (diagnosing
  red CI runs).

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
   - Strict OpenAPI 3.1 (`additionalProperties: false`), whole-second UTC timestamps, matching `refusals.yaml` and `edge.yaml` / `bff.yaml`, zero `json`/`jsonb` domain columns in `data/*.yaml`, updated golden samples in `samples/manifest.json`.
3. **Rust Domain and Production Services (`<services_root>/`):**
   - Strict crate layer and bounded-context isolation; zero `unsafe` code; zero `serde`/`async`/I/O in `<context>-domain`.
   - Every module declares valid `@implements` IDs; every context-owned `Business Rule` is covered in `<context>-domain` `@implements` with unit tests covering every `# Examples` row; 100% of `<contracts_root>/samples/manifest.json` round-trips cleanly and fast in-memory multi-context tests pass.
   - Forward-only relational SQL migrations only (never mutating historical migrations); every `envcfg` variable documented; production Dockerfile stage excludes dev features and dev binaries.
4. **Verification, Portals, Attestation, and Kit Purity (`<tests_root>/`, `<web_root>/`, `<kit_root>/`):**
   - Rule executor binds every `# Examples` row text & hash; receipts live outside `<kb_root>/` (`target/receipts/`) and pass `--strict-commit` with `git_dirty = false` after final commit.
   - When `<web_root>/` is present: pure business/UX Gherkin `.feature` files (zero `*.steps.*` files, zero selector/HTTP/wire/framework leaks, `>= 1 Then` per scenario, zero duplicate scenarios overlapping `# Design:` IDs), deterministic `createContractTestServer` + `vitest-axe` `*.test.ts(x)` portal floors, `<contracts_root>/bff.yaml` `use_case` coverage, and TypeScript checks pass via `make check` with zero cross-portal imports, browser `page.route` mocks, or raw hex token bypasses; and when portal `.feature` slices or UI flows changed, independent `acceptance-test` (`portal-browser`) receipts pass `specctl evidence verify --check-tree`.
   - `<kit_root>/` contains zero project vocabulary, zero Cargo workspace inheritance (`.workspace = true`), and self-contained `<kit_root>/typescript/` packages passing `specctl extract-check`.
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

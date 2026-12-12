---
name: triage-ci
description: "Read-only CI failure classifier and remediation router orchestrated via flow (or explicit /triage-ci): inspect failing CI job logs and artifacts, isolate the first root failure across fmt/clippy/tests/specctl/attest/e2e/docker/workflow layers, and hand off to the exact owning remediation skill without blind trial-and-error patch loops."
---

# Triage CI

Diagnose a failing CI run or local verification suite deterministically and
route remediation to the owning layer skill.

## Entry Contract

- Selected by `flow` (or explicit `/triage-ci`) whenever remote CI checks fail
  or a multi-gate check fails with a non-obvious cause.
- **Strictly diagnostic:** `triage-ci` reads logs and classifies the root cause;
  it **never** pushes speculative commits, weakens linters/tests, adds arbitrary
  `sleep` delays, or bypasses `specctl` gates.

## Procedure

1. **Collect the failing run and isolate the first root error:**
   - Read failing check status and logs using native CI log tools when
     available, or `gh run list` / `gh run view <run-id> --log-failed`.
   - **Crucial for live-stack CI jobs:** Post-failure diagnostic steps (such as
     `Show service logs` running `docker compose ps --all` and
     `docker compose logs`) exit `0` and are hidden by `--log-failed`! Use
     `gh run view <run-id> --job <job-id> --log` to inspect inline service logs,
     and `gh run download <run-id> -n attestation-receipts` if inspecting
     uploaded receipt artifacts.
   - Locate the **earliest failing command and error message**, ignoring
     downstream cascading errors.
2. **Classify into the owning layer and remediation track:**

| CI failure signature | Owning layer | Remediation skill / track |
| :--- | :--- | :--- |
| `cargo fmt --check` or `cargo clippy` warning/error | Rust formatting / lints | `fix-bug` (or `safe-refactor` for structural lint) |
| `cargo test` unit, golden-sample, or in-memory failure | Rust domain / service / test | `fix-bug` if code violates `<kb_root>/` & `<contracts_root>/`; escalate to `add-requirement` if spec changed |
| `specctl okf check` or `specctl profile check` (frontmatter order, stale `verified:`, `index.md` mismatch, broken link, orphan rule) | `<kb_root>/` | Owning KB skill (`write-rule`, `model-operation`, `model-concept`, `record-decision`, `define-context`) |
| `specctl contracts check` (OpenAPI, JSON Schema, `refusals.yaml`, `edge.yaml`, `data/*.yaml`, `manifest.json`) | `<contracts_root>/` | `sync-contracts` |
| `specctl trace` or `specctl invariants` (missing `@implements` / `# Design:`, `# Examples` test floor, layer or portal boundary leak, arbitrary color token bypass, `envcfg` doc gap, `Dockerfile`/`compose.yaml`) | `<services_root>/` / `<web_root>/` / `<tests_root>/` | `implement-service`, `design-domain`, or `implement-ui-feature` |
| `make web-check` (`pnpm`, TypeScript `tsc`, Vitest, `vitest-axe`, or Gherkin step failure) | `<kit_root>/typescript/` or `<web_root>/` | `build-ui-kit` (toolkit primitive/token) or `implement-ui-feature` (portal slice) |
| `specctl extract-check` (forbidden domain term, skill frontmatter error, `.workspace = true`, path escaping `<kit_root>/`, missing `pnpm-lock.yaml`, standalone Rust/TS test failure) | `<kit_root>/` | `add-building-block` or `build-ui-kit` |
| `specctl attest` (`git_dirty=true`, unbound `Business Rule`, `# Examples` row text/SHA-256 mismatch, stale receipt hash) | Deterministic rule executor / `<kb_root>/computations/` | `attest` |
| Live container startup, Hurl scenario, or race script failure in `attestations` job | Live stack / adapter / race | Inspect full `--job <id> --log` service logs -> `e2e` + `fix-bug` (or `implement-adapter`) |
| Production Docker stage (`[invariants].prod_stage_name` in `project.toml`), `Cargo.lock` (`--locked`), or `.github/workflows/` step error | Build / CI configuration | `fix-bug` / `safe-refactor` |

3. **Report diagnosis and hand off without double-checkpointing:**
   - State the exact failing job/step, quoted root error, owning layer, and
     selected remediation track/skill.
   - Hand off directly to the selected track (`add-requirement` or
     `safe-refactor` will run `assess-impact` and own its single pre-edit
     checkpoint; for single-layer specialist remediations, run `review-change`
     locally before committing and pushing).

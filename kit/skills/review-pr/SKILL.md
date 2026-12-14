---
name: review-pr
description: "Read-only adversarial four-layer and test-coverage Pull Request reviewer orchestrated via flow (or explicit /review-pr): inspect a remote PR or base...head branch diff across <kb_root>/, <contracts_root>/, <services_root>/, <tests_root>/, <web_root>/, and <kit_root>/ purity, probe for silent coverage gaps or tautological tests, and report severity-ranked actionable findings without editing the working tree or merging."
---

# Review Pull Request

Perform an independent, adversarial review of a Pull Request or `base...head`
branch diff using the repository's four-layer architecture and coverage standards.

## Entry Contract

- Selected by `flow` (or explicit `/review-pr`) when reviewing an external PR or
  running an adversarial pre-merge review on a branch.
- **Strictly read-only & non-merging:**
  - Never modify tracked files or pop/alter stashes in the active checkout (if
    running mutation probes, use an isolated temporary copy/worktree and clean it
    up before returning).
  - **Never merge a PR** — even if the user prompt conditionally pre-authorizes
    merging (e.g. *"review and merge if LGTM"*). Output the review report first
    and require a separate post-review human confirmation before any merge.
  - Never stamp `human:<id>` (`okf-verify`).
- **Distinct from `review-change`:** `review-change` is the author's local DoD
  execution gate; `review-pr` challenges whether passing gates still hide logic,
  contract, governance, or test-coverage defects.

## Adversarial Review Checklist

1. **Git, CI & Build Hygiene:**
   - Missing replacement files, orphaned deletions, unintended workflow/Docker
     changes, secrets, or `dev_only_features` / `dev_only_binaries` leaking into
     the production Dockerfile stage (`[invariants].prod_stage_name` in
     `project.toml`).
2. **Knowledge Bundle & OKF Governance (`<kb_root>/`):**
   - Pure business language in domain docs; exhaustive boundary `# Examples`
     rows; closed bidirectional `# Applies in` <-> `# Rules applied` and `FR-*`
     links.
   - `generated.at` refreshed on modified docs with stale `verified:` entries
     removed (`status: stable` reset to `draft` unless re-approved by a human);
     zero fabricated `human:` stamps; historical body of deprecated ADRs
     preserved (`status: deprecated`, `superseded_by`).
   - Design guides and ADRs make accurate claims about in-memory test harness
     limits vs production storage/transport guarantees.
3. **Contracts (`<contracts_root>/`):**
   - Strict OpenAPI 3.1 (`additionalProperties: false`, UTC RFC 3339 patterns),
     matching `refusals.yaml` priorities and `edge.yaml` / `bff.yaml` auth routes,
     zero `json`/`jsonb` domain columns in `data/*.yaml`, complete `samples/manifest.json`.
4. **Rust Services, Coverage Quality & `<kit_root>/` Purity (`<services_root>/`, `<tests_root>/`, `<kit_root>/`):**
   - Layer isolation (`domain` pure/sync; `application` free of drivers/`serde`;
     `infra` <-> `presentation` isolated; zero cross-context imports), accurate
     `@implements`, forward-only SQL migrations, `envcfg` documentation parity.
   - **Coverage & mutation scrutiny (beyond green `cargo test`):** Check whether
     deleting idempotence journals, requester isolation checks, duplicate-event
     deduplication, retry/backoff branches, optimistic-concurrency conflict
     handling, or router boundary validations would still leave all tests green.
   - `<kit_root>/` maintains zero project vocabulary, valid single-line skill
     frontmatter, and self-contained `Cargo.toml` and `<kit_root>/typescript/`
     `package.json` manifests passing `specctl extract-check`.
5. **BFF Gateways and Hybrid Gherkin Portals (`<web_root>/`, when touched):**
   - Declarative BFF configurations contain zero embedded domain logic and keep
     existing per-context gateways and attestations intact.
   - Macro-components carry pure business/UX `# Design:` Gherkin `.feature` files
     (zero `*.steps.*` files, zero selector/HTTP/wire/framework leaks, `>= 1 Then`
     per scenario, zero weakening of `.feature` expectations to hide UI bugs)
     paired with `@implements` modules covering every portal `use_case` in
     `<contracts_root>/bff.yaml`.
   - Deterministic `*.test.ts(x)` suites bind `createContractTestServer` strictly
     to `<contracts_root>/samples/` and `<contracts_root>/refusals.yaml` (no
     hand-rolled mocks or `page.route` interception), pass `vitest-axe`, and never
     hardcode arbitrary hex colors or cross-portal imports; and touched portal UI
     slices are backed by verified independent real-browser evidence
     (`specctl evidence verify --check-tree`).

## Output Format

1. **Verdict:** Ready to merge / Needs changes before merge, plus exact summary
   of what was executed vs inspected statically.
2. **Findings ranked by severity (`Critical`, `High`, `Medium`, `Low`):**
   - Exact file path and line range.
   - Concrete failure mode or surviving mutation.
   - Minimal, actionable fix.

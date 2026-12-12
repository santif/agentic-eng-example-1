---
type: Architecture Decision
title: "ADR-0015 Independent agentic real-browser portal verification and mechanical evidence model"
description: "Verify durable business/UX Gherkin portal slices and cross-actor acceptance journeys through an independent read-only Verifier Agent driving a real browser against the live containerized stack with mechanical Then assertions, secret-redacted evidence, and offline specctl evidence verify validation outside OKF §10 attestation."
tags: [ordering, billing, shipping, notifications, decision, edge, architecture]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T14:15:00Z" }
x-spec-id: ADR-0015
---

# Context

Maintaining persistent `<slice>.steps.tsx` Gherkin glue files coupled to jsdom and per-scenario MSW handlers creates two failure modes in AI-assisted frontend delivery:

1. **Specification coupling and maintenance churn:** Step glue locks Gherkin wording to DOM structure, mocking boilerplate, and simulated browser APIs rather than testing real browser layout, computed OKLCH contrast, cookie/CSRF BFF sessions, and full-stack persistence.
2. **Self-certification risk when the implementer writes both UI and step glue:** An agent implementing a feature can inadvertently align test glue with its own implementation assumptions, whereas free-form exploratory browser checks without mechanical verdicts risk agent complacency (declaring `PASS` without deterministic assertions or unredacted session leaks in logs).

We need Gherkin to serve as a durable, selector-free specification of observable UX and business behavior ([ADR-0014](adr-0014-multi-design-system-ui-kit-and-gherkin-frontends.md)) while ensuring every functional verification run is independent, mechanically asserted against the real containerized stack, secret-safe, and strictly separated from OKF v0.3 §10 deterministic attestation ([ADR-0010](adr-0010-deterministic-attested-computations.md)).

# Decision

Adopt an independent agentic real-browser verification and mechanical evidence model across `web/`, `tests/acceptance/`, `@kit/testing`, and `specctl`:

1. **Orthogonal Gherkin scope with zero duplication (`specctl trace`):**
   - **Single-portal / single-actor slice behavior** lives exclusively in `web/apps/<portal>/src/features/<slice>/<slice>.feature`, co-located with `// @implements ...` modules.
   - **Multi-actor / cross-context / asynchronous business journeys** (spanning multiple portals, background workers, payment settlement, or outbound e-mail) live exclusively in `tests/acceptance/features/*.feature`.
   - Both locations obey identical lexical and structural Gherkin purity rules enforced by `specctl trace`: every scenario must contain at least one `Then` step and non-empty step bodies, and zero Gherkin lines may reference CSS/DOM/XPath/test-id selectors, HTTP verbs/paths/status codes, wire headers (`X-CSRF-Token`, `Idempotency-Key`, `application/json`), OpenAPI `snake_case` wire property names, or framework/mock identifiers (`React`, `Vitest`, `Playwright`, `MSW`, `useSample`, `@no-http`). `specctl trace` fails if any portal scenario and acceptance scenario share overlapping `# Design:` IDs and the same normalized scenario title.
2. **Strict Implementer vs. Independent Verifier separation:**
   - The **Implementer Agent** (`implement-ui-feature`) authors `<slice>.feature`, UI components (`// @implements`), and the fast deterministic floor (`*.test.ts(x)` covering per-`operationId` `ContractTestServer` client tests and `light`/`dark` `vitest-axe` smoke checks), and is **prohibited from self-certifying** functional Gherkin scenarios.
   - The **Independent Verifier Agent** (`acceptance-test` in `portal-browser` or `cross-actor-journey` mode) runs in a **fresh, isolated agent context** with **read-only access** to `kb/`, `contracts/`, `services/`, `web/`, and `tests/`, and write access restricted strictly to gitignored report/evidence directories (`target/ui-evidence/<run-id>/` or `tests/acceptance/reports/`). The Verifier may never edit `.feature` expectations, UI code, or backend services.
3. **Mechanical anti-complacency browser harness (`@kit/testing` + `playwright-core` + `axe-core`):**
   - Runs against the real containerized Docker Compose stack (`make up`: PostgreSQL, Redis, NATS JetStream, Mailpit, `ops`, context APIs/gateways, and the declarative Rust BFFs serving compiled static SPA assets) under exclusive `flock` on `tests/.shop.lock`.
   - The Verifier Agent decides *how* to navigate and interact using accessible ARIA roles, names, and labels (`clickByRole`, `fillByLabel`, `selectByLabel`, `pressKey`), but **cannot declare a `Then` step `PASS` by prose judgment**:
     - Every `Then`-phase step verdict is computed by deterministic `@kit/testing` assertion primitives (`expectVisibleByRole`, `expectTextVisible`, `expectHidden`, `expectElementCount`, `expectOrderedTexts`, `expectPathname`, `expectInputValueByLabel`, `expectAxeClean`) recording `{ kind, expected, observed, passed }`, capturing a PNG screenshot and an ARIA accessibility snapshot.
     - The harness attaches automatic page listeners for `console.error`, uncaught `pageerror`, and unexpected HTTP `>=500` or `403` responses, and executes `axe-core` in real Chromium layout (with computed OKLCH color contrast enabled across `light` and `dark` modes).
     - Any `Then`-phase step that finishes with zero recorded mechanical assertions, or where `.feature` wording is genuinely ambiguous, automatically degrades the step and scenario to **`INCONCLUSIVE`** (a blocking non-pass status), never `PASS`.
4. **Strict `Given` / `When` / `Then` phase capability boundaries:**
   - **`Given` (and `Background:`):** May invoke registered environment setup capabilities — `ops` control-plane `/reset`, `/clock` (freeze/advance), `/tokens` (role JWT minting), `/settled` (asynchronous quiescence), domain precondition seeding exclusively through public context gateways with `Idempotency-Key` (never raw SQL), and BFF `/auth/session` session-cookie bootstrap in `Background:` of authenticated feature slices.
   - **`When`:** Setup capabilities are mechanically blocked by the harness (`PhaseBoundaryViolationError`); all user actions must execute through the real browser UI.
   - **`Then`:** Setup capabilities remain blocked; outcomes are asserted through the real browser UI, including reload/re-query persistence checks after mutating commands so transient optimistic UI state cannot mask unpersisted writes.
5. **Four-state evidence contract, content-hash binding, and mandatory secret redaction (`specctl evidence verify`):**
   - Every scenario and step records a closed status: `PASS`, `FAIL`, `BLOCKED` (infrastructure/stack impediment outside UI logic), or `INCONCLUSIVE` (missing mechanical `Then` assertion or ambiguous specification wording; `SKIPPED` is permitted solely on steps trailing a `FAIL`/`BLOCKED`/`INCONCLUSIVE` step within a non-`PASS` scenario).
   - Evidence is written to gitignored `target/ui-evidence/<run-id>/` (`evidence.json`, `report.md`, `screenshots/*.png`) and binds directly to `feature_sha256` (checked before and after execution, aborting if the `.feature` file mutates mid-run) and `tree_sha256` (deterministic hash over `web/`, `contracts/`, and BFF configuration, avoiding circular invalidation when `git commit` advances `HEAD`).
   - All harness network/HAR traces, `evidence.json`, and `report.md` automatically redact bearer/dev JWTs (`eyJ...`), `Cookie`, `Set-Cookie`, `Authorization`, and `X-CSRF-Token` values to `[REDACTED]`.
   - `specctl evidence verify <dir>` (invoked during pre-PR verification and `review-change` when UI slices change, outside fast CI `specctl check`) deterministically validates JSON schema integrity, live on-disk `feature_sha256` (and optional `--check-tree`), exact 1:1 coverage of every expanded scenario and step (`Background:`, `Rule:`, `Scenario Outline:` `Examples:`), mechanical `Then` assertions + existing PNG files + clean `axe`/console/HTTP5xx state on every `PASS` scenario, and zero unredacted secrets across `evidence.json`, `report.md`, and `.har` files.
6. **Defect promotion, residual risk, and strict separation from OKF §10 attestation:**
   - Any genuine `FAIL` uncovered by agentic browser verification is remediated via `fix-bug` by promoting the failure into a fast deterministic regression test (unit, `ContractTestServer`, or Hurl E2E) alongside the fix.
   - Residual LLM interpretation variability is bounded by the mandatory deterministic `make web-check` floor ([ADR-0014](adr-0014-multi-design-system-ui-kit-and-gherkin-frontends.md)), live Hurl/race gates (`make test-e2e`, `make test-races`), and `specctl evidence verify`.
   - Per [ADR-0010](adr-0010-deterministic-attested-computations.md), agentic browser runs remain **strictly outside OKF v0.3 §10 deterministic attestation**: they never emit receipts under `target/receipts/` and never stamp `verified:` in `kb/`.

# Consequences

- Gherkin `.feature` files remain clean, business-durable artifacts co-located with portal slices (`web/`) or cross-actor journeys (`tests/acceptance/`), completely decoupled from DOM selectors and MSW boilerplate.
- Independent real-browser verification catches real layout, OKLCH contrast, BFF cookie/CSRF, routing, and persistence defects against the containerized stack while mechanically preventing false `PASS` verdicts and credential leaks in evidence artifacts.
- Fast inner-loop and GitHub Actions CI (`make check` and `make attest-all`) remain 100% deterministic and zero-LLM-cost, while pre-PR portal verification produces machine-auditable evidence (`specctl evidence verify`).

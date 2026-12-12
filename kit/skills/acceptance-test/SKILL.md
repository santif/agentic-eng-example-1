---
name: acceptance-test
description: "Unified real-browser and stakeholder Gherkin behavioral verifier (invoked via flow, add-requirement Phase 4, fix-bug, or explicit /acceptance-test): run independent read-only Verifier Agent real-browser portal checks (portal-browser mode) on <web_root>/apps/<portal>/src/features/<slice>/<slice>.feature or cross-actor journeys (cross-actor-journey mode) on <tests_root>/acceptance/features/*.feature against the live local stack under exclusive flock, validate receipts via specctl evidence verify, and restore clean stack state. Strictly outside OKF §10 deterministic attestation (attest) and deterministic Hurl/race gates (e2e)."
---

# Unified Real-Browser & Stakeholder Gherkin Verification

Execute pure business/UX Gherkin `.feature` specifications against the live containerized
local stack in one of two modes — **`portal-browser`** (independent real-browser portal
verification) or **`cross-actor-journey`** (multi-actor stakeholder journeys) — emit
structured machine-checkable evidence (`evidence.json` + `report.md`), verify integrity
with `specctl evidence verify`, and restore clean stack state.

## Modes & Entry Contract

1. **Mode A — `portal-browser` (mandatory when `<web_root>/apps/<portal>/` UI slices or `.feature` files change):**
   - Executed by an **independent fresh-context read-only Verifier Agent** separate from the
     Implementing Agent that authored `<web_root>/`.
   - **Hard independence & read-only rule:** The Verifier Agent MUST NOT edit `<web_root>/`,
     `<services_root>/`, `<contracts_root>/`, `<kb_root>/`, or any `.feature` file. It loads
     each target `<web_root>/apps/<portal>/src/features/<slice>/<slice>.feature` via
     `loadFeatureSpec` (`@kit/testing/browser`), drives a real Chromium browser
     (`playwright-core` + `axe-core`) via `createBrowserVerificationSession` against the
     live BFF + upstream stack (`make up`), writes untracked evidence under
     `target/evidence/<run-id>/<portal>/<slice>/`, and validates every receipt with
     `specctl evidence verify target/evidence/<run-id> --check-tree`.
2. **Mode B — `cross-actor-journey` (optional stakeholder validation on `<tests_root>/acceptance/features/*.feature`):**
   - Executes end-to-end multi-actor business scenarios across active portals and/or public
     edge gateways + development control plane, emitting structured evidence under
     `target/evidence/<run-id>/journeys/` (validated with `specctl evidence verify`) or
     exploratory reports under `<tests_root>/acceptance/reports/`.
3. **Never substitute `acceptance-test` for `e2e` deterministic Hurl/race gates or `attest` OKF §10 receipts.**

## Governance & Anti-Complacency Boundaries

- **Strictly outside OKF §10 deterministic attestation:** Never stamp `verified:` in
  `<kb_root>/` (`okf-verify` is human-only) and never write into `target/receipts/`.
- **Immutable `.feature` truth:** `createBrowserVerificationSession` and
  `specctl evidence verify` check `feature_sha256` before and after execution (and
  `tree_sha256` with `--check-tree`). Never weaken or rewrite a `.feature` expectation to
  force a `PASS`.
- **Closed verdict vocabulary (`PASS` | `FAIL` | `BLOCKED` | `INCONCLUSIVE`):**
  - Every `PASS` `Then`-phase step MUST record `>= 1` passing mechanical assertion
    (`expectVisibleByRole`, `expectTextVisible`, `expectHidden`, `expectElementCount`,
    `expectOrderedTexts`, `expectPathname`, `expectInputValueByLabel`, `expectAxeClean`), a
    valid on-disk PNG screenshot, and a non-empty `aria_snapshot`. Any `Then` step with `0`
    mechanical assertions is automatically downgraded to `INCONCLUSIVE`.
  - Every `PASS` scenario MUST complete a real-browser `axe-core` audit with `0`
    `serious`/`critical` violations and `0` `console.error`, uncaught `pageerror`, or
    unexpected HTTP `>= 500` / unallowlisted `403` responses.
- **Strict phase separation (`Given` vs `When` vs `Then`):**
  - Privileged setup capabilities (`POST /reset`, frozen clock `PUT /clock`, token minting
    `POST /tokens`, BFF dev session exchange `POST /auth/session`, upstream seeding) are
    permitted **only in `Given`**.
  - `When` drives the real UI exclusively through accessible ARIA roles, labels, and
    keyboard interactions (`clickByRole`, `fillByRole`, `fillByLabel`, `selectByLabel`,
    `pressKey`, `navigate`) — never `page.route` network mocks or direct storage injection.
  - `Then` performs read-only DOM/ARIA/URL/axe observation and mechanical assertions only.
- **Secret redaction:** Never persist raw JWTs (`eyJ...`), `Cookie`, `Set-Cookie`,
  `Authorization`, or `X-CSRF-Token` values in `evidence.json`, `report.md`, or `.har` traces.

## Inputs to Read

- `project.toml` and `<kb_root>/decisions/` (frontend governance and agentic browser evidence ADRs).
- Target `.feature` file(s) under `<web_root>/apps/<portal>/src/features/<slice>/` (`portal-browser`) or `<tests_root>/acceptance/features/` (`cross-actor-journey`).
- `<contracts_root>/bff.yaml`, `<contracts_root>/edge.yaml`, and `<kb_root>/design/edge-and-adapters.md` (gateway/BFF ports, session exchange, and dev control-plane endpoints).
- `@kit/testing/browser` (`loadFeatureSpec`, `createBrowserVerificationSession`, `computeTreeSha256`).

## Procedure

1. **Acquire exclusive live-stack access (never run concurrently with `make test-e2e`, `make test-races`, or `make attest-all`):**
   - Ensure the containerized stack is healthy (`make up`) and serialize execution under the
     exclusive `flock` lock file in `<tests_root>/` (shared with `<tests_root>/e2e/run.sh`
     and `<tests_root>/races/run.sh`).
2. **Reset deterministic baseline before each scenario (`Given` capabilities):**
   - Reset development state (`POST /reset`), freeze or set the development clock
     (`PUT /clock`), mint actor test tokens (`POST /tokens`), and establish authenticated
     browser sessions via the BFF dev session endpoint (`POST /auth/session`) when testing
     session-authenticated portals.
3. **Execute scenario steps via `@kit/testing/browser` in an ephemeral runner:**
   - Place any one-off TypeScript/ESM runner script in an untracked temporary directory
     (e.g. `target/evidence/<run-id>/runner.mjs`, deleted or left untracked under `target/`)
     — never commit persistent `*.steps.*` files into `<web_root>/`.
   - Bind `loadFeatureSpec` + `createBrowserVerificationSession` and execute every expanded
     `Background:`, `Rule:`, and `Scenario Outline:` step in order, waiting for async
     convergence (`GET /settled` where cross-context reactions are involved).
4. **Verify emitted evidence mechanically:**

```sh
cargo run --quiet --package specctl -- trace
cargo run --quiet --package specctl -- evidence verify target/evidence/<run-id> --check-tree
```

   - For diagnostic inspection of expected `FAIL` / `BLOCKED` / `INCONCLUSIVE` runs before
     fixing implementation defects, `--allow-non-pass` validates schema, hashes, step
     coverage, and secret redaction while reporting the non-pass verdict honestly.
5. **Restore clean stack state:**
   - Reset dev state (`POST /reset`), unfreeze clock (`DELETE /clock`), remove any temporary
     runner scratch files outside `target/`, and run `make down` if the stack was started
     solely for this verification session.

## Verification Gate

- `cargo run --quiet --package specctl -- trace` exits `0`.
- `cargo run --quiet --package specctl -- evidence verify target/evidence/<run-id> --check-tree` exits `0` (`PASS` required for feature completion).
- Working tree has zero edits to `.feature` or source files from the verifier run, and the container stack is restored clean or torn down.

---
name: acceptance-test
description: "Unified real-browser and stakeholder Gherkin behavioral verifier (invoked via flow, add-requirement Phase 4, fix-bug, or explicit /acceptance-test): run independent read-only Verifier Agent real-browser portal checks (portal-browser mode) on <web_root>/apps/<portal>/src/features/<slice>/<slice>.feature or cross-actor journeys (cross-actor-journey mode) on <tests_root>/acceptance/features/*.feature against the live local stack under exclusive flock, validate receipts via specctl evidence verify, and restore clean stack state. Strictly outside OKF §10 deterministic attestation (attest) and deterministic Hurl/race gates (e2e)."
---

# Unified Real-Browser & Stakeholder Gherkin Verification

Execute pure business/UX Gherkin `.feature` specifications against the live containerized
local stack in one of two modes — **`portal-browser`** (independent real-browser portal
verification emitting `target/evidence/<run-id>/` receipts verified via
`specctl evidence verify --check-tree`) or **`cross-actor-journey`** (multi-actor
stakeholder journeys under `<tests_root>/acceptance/features/*.feature`) — and restore
clean stack state.

## Modes & Entry Contract

1. **Mode A — `portal-browser` (mandatory when `<web_root>/apps/<portal>/` UI slices or `.feature` files change):**
   - Executed by an **independent fresh-context read-only Verifier Agent** separate from the
     Implementing Agent that authored `<web_root>/`.
   - **Hard independence, read-only & cold-start black-box rule:** The Verifier Agent MUST NOT
     edit `<web_root>/`, `<services_root>/`, `<contracts_root>/`, `<kb_root>/`, or any
     `.feature` file, and in `portal-browser` mode it **MUST NOT consult prior `runner.ts`
     scripts or read portal React/UI implementation source files
     (`<web_root>/apps/<portal>/src/**/*.{ts,tsx}`)** to copy selectors or `aria-label`
     values. It derives all interactions strictly as a black-box user from each target
     `<web_root>/apps/<portal>/src/features/<slice>/<slice>.feature` (loaded via
     `loadFeatureSpec` from **`@kit/testing/browser`**, never from the root `@kit/testing`
     jsdom barrel), `<contracts_root>/` contracts (for `Given` seeding and dev session
     bootstrap), and live inspection of the browser-rendered ARIA accessibility tree, driving
     a real Chromium browser (`playwright-core` + `axe-core`) via
     `createBrowserVerificationSession` against the live BFF + upstream stack (`make up`),
     writing untracked evidence (including redacted `.har` traces by default) under
     `target/evidence/<run-id>/<portal>/<slice>/`, and validating every receipt with
     `specctl evidence verify target/evidence/<run-id> --check-tree`.
2. **Mode B — `cross-actor-journey` (optional stakeholder validation on `<tests_root>/acceptance/features/*.feature`):**
   - Executes end-to-end multi-actor business scenarios across public edge gateways, active
     portals, and the development control plane (`POST /reset`, `PUT /clock`, `POST /tokens`,
     `GET /settled`). Whenever a journey requires external-world events inside `When` steps
     (such as advancing the clock, settling external callbacks, or switching actor gateways),
     run as an exploratory gateway/API journey writing a timestamped report to
     `<tests_root>/acceptance/reports/<YYYYMMDD-HHMMSS>-report.md`; emit
     `target/evidence/<run-id>/` browser receipts only for browser-driven slices obeying
     `Given`-only setup capabilities.
3. **Never substitute `acceptance-test` for `e2e` deterministic Hurl/race gates or `attest` OKF §10 receipts.**

## Governance & Anti-Complacency Boundaries

- **Strictly outside OKF §10 deterministic attestation:** Never stamp `verified:` in
  `<kb_root>/` (`okf-verify` is human-only) and never write into `target/receipts/`.
- **Immutable `.feature` truth:** `createBrowserVerificationSession` and
  `specctl evidence verify` check `feature_sha256` before and after execution (and
  `tree_sha256` with `--check-tree`). Never weaken or rewrite a `.feature` expectation to
  force a `PASS`.
- **Closed verdict vocabulary (`PASS` | `FAIL` | `BLOCKED` | `INCONCLUSIVE`):**
  - Every `PASS` `When`-phase step in `portal-browser` mode MUST record `>= 1` browser UI
    action (`clickByRole`, `fillByRole`, `fillByLabel`, `selectByLabel`, `pressKey`,
    `navigate`, `reload`), with automatic network-quiescence + render-frame settling.
  - Every `PASS` `Then`-phase step MUST have an empty `actions` array and record `>= 1`
    passing mechanical assertion from the closed primitive set (`expectVisibleByRole`,
    `expectFocusedByRole`, `expectTextVisible`, `expectHidden`, `expectElementCount`,
    `expectOrderedTexts`, `expectPathname`, `expectInputValueByLabel`, `expectAxeClean`), a
    valid on-disk PNG screenshot, and a non-empty `aria_snapshot`. Any `Then` step with `0`
    mechanical assertions is automatically downgraded to `INCONCLUSIVE`, and `specctl evidence verify`
    mechanically rejects any `Then` step with non-empty `actions` or invalid RFC 3339
    `started_at` / `finished_at` timestamps (`finished_at >= started_at`).
  - Every `PASS` scenario MUST complete a real-browser `axe-core` audit across `light` and
    `dark` color schemes (`emulateMedia({ colorScheme })`) with `0` `serious`/`critical`
    violations and `0` `console.error`, uncaught `pageerror`, failed/dangling network
    requests, or unexpected HTTP `>= 400` responses:
    - **Strict `>= 400` HTTP policy (`ctx.allowHttpStatus`):** Every expected HTTP `4xx`
      response in a scenario (including anonymous `GET /auth/session` -> `401` on sign-in
      screens and expected domain/edge refusals `400/401/403/404/409/422/429`) MUST be
      explicitly declared in `Given` or `When` via `ctx.allowHttpStatus(status, pathPattern?)`
      (recorded in `step.actions` and cross-checked against `network_trace` by
      `specctl evidence verify`). Any unallowlisted `4xx` response (such as an optimistic UI
      masking a `422` or a broken `404` asset) fails the scenario.
    - **HTTP `5xx` responses (`>= 500`, e.g., `502/503/504`) can never be allowlisted in
      real-browser runs** (`allowHttpStatus(>= 500)` throws `BrowserVerificationIntegrityError`);
      upstream unavailability refusals (`502/503/504`) belong to the deterministic
      `ContractTestServer` floor (`useRefusal(...)`).
  - **Negative-assertion stability window (`negativeStabilityMs`):** `expectHidden`,
    `expectElementCount(..., 0)`, and `expectOrderedTexts(..., [])` hold a configurable
    post-quiescence stability window (`negativeStabilityMs`, default `280 ms`) while
    re-checking network quiescence and visibility so debounced UI inputs cannot produce
    false `PASS` verdicts.
  - **Modal `Dialog` `aria-hidden` background visibility:** While a modal `Dialog` is open,
    accessible dialog primitives mark the background document `aria-hidden="true"`, so
    role-based ARIA queries filter out background page banners (`role="status"` /
    `role="alert"`). To verify that no background confirmation notice appeared on a refused
    modal action, check visible text absence via `expectHidden(...)` while open and/or
    inspect after dismissing the dialog in an explicit `When` step.
- **Strict phase separation (`Given` vs `When` vs `Then`):**
  - Privileged setup capabilities (`POST /reset`, frozen clock `PUT /clock`, token minting
    `POST /tokens`, BFF dev session exchange `POST /auth/session`, upstream seeding) are
    permitted **only in `Given`**.
  - `When` drives the real UI exclusively through accessible ARIA roles, labels, and
    keyboard interactions (including explicit page reloads when verifying persistence across
    navigation/reload) — never `page.route` network mocks or direct storage injection.
  - `Then` steps are **strictly observational**: every setup capability, HTTP/failure
    allowlist, color-scheme mutation (`setColorScheme`), browser navigation/reload
    (`navigate`, `reload`), and mutating UI input (`click*`, `fill*`, `select*`, `pressKey`)
    is mechanically blocked in `Then` (`PhaseBoundaryViolationError`), and
    `specctl evidence verify` rejects any `Then`-phase step whose `actions` array is
    non-empty. Page reloads and dialog dismissals must always be declared as explicit `When`
    steps in the `.feature` file.
  - **Specification defect escalation (`INCONCLUSIVE`, never hidden workarounds):** If a
    `.feature` scenario places a UI action or undeclared reload inside a `Then` step, or
    promises behavior in its `Scenario:` title that is absent from its `Given`/`When`/`Then`
    steps, the Verifier Agent MUST emit **`INCONCLUSIVE`** (`throw new StepInconclusiveError(...)`)
    rather than compressing hidden UI round-trips into an earlier `When` step or substituting
    UI navigation with `reload()`.
- **Secret redaction:** Never persist raw JWTs (`eyJ...`), full-line `Cookie`/`Set-Cookie`
  headers, sensitive query parameters, `Authorization`, or `X-CSRF-Token` values in
  `evidence.json`, `report.md`, or `.har` traces.

## Inputs to Read

- `project.toml` and `<kb_root>/decisions/` (frontend governance and agentic browser evidence ADRs).
- Target `.feature` file(s) under `<web_root>/apps/<portal>/src/features/<slice>/` (`portal-browser`) or `<tests_root>/acceptance/features/` (`cross-actor-journey`).
- `<contracts_root>/bff.yaml`, `<contracts_root>/edge.yaml`, and `<kb_root>/design/edge-and-adapters.md` (gateway/BFF ports, session exchange, and dev control-plane endpoints).
- `@kit/testing/browser` (`loadFeatureSpec`, `createBrowserVerificationSession`, `computeTreeSha256`) and `<kit_root>/typescript/packages/testing/bin/run-verifier.mjs`.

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
   - Place the one-off TypeScript/ESM runner script in untracked
     `target/evidence/<run-id>/runner.ts` (never commit `*.steps.*` files into `<web_root>/`),
     importing `{ loadFeatureSpec, createBrowserVerificationSession } from '@kit/testing/browser'`.
   - Execute it via the toolkit's built-in module-hook runner (which resolves
     `@kit/testing/browser` from `<kit_root>/typescript/` regardless of the script's location):

```sh
node <kit_root>/typescript/packages/testing/bin/run-verifier.mjs target/evidence/<run-id>/runner.ts
```

4. **Verify emitted evidence mechanically (`portal-browser`):**

```sh
cargo run --quiet --package specctl -- trace
cargo run --quiet --package specctl -- evidence verify target/evidence/<run-id> --check-tree
```

   - For diagnostic inspection of expected `FAIL` / `BLOCKED` / `INCONCLUSIVE` runs before
     fixing implementation defects, `--allow-non-pass` validates schema, hashes, step
     coverage, and secret redaction while reporting the non-pass verdict honestly.
5. **Restore clean stack state:**
   - Reset dev state (`POST /reset`), unfreeze clock (`DELETE /clock`), remove any temporary
     scratch files outside `target/`, and run `make down` if the stack was started solely
     for this verification session.

## Verification Gate

- `cargo run --quiet --package specctl -- trace` exits `0`.
- For `portal-browser` runs, `cargo run --quiet --package specctl -- evidence verify target/evidence/<run-id> --check-tree` exits `0` (`PASS` required for feature completion).
- Working tree has zero edits to `.feature` or source files from the verifier run, and the container stack is restored clean or torn down.

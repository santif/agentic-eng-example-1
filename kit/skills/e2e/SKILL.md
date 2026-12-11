---
name: e2e
description: "Phase-4 live-stack verification specialist (invoked via flow -> add-requirement, fix-bug, or triage-ci, or explicit /e2e): run, diagnose, or extend deterministic Hurl scenarios (<tests_root>/e2e/) and container fault/ordering race scripts (<tests_root>/races/) against the containerized local stack under exclusive lock. Distinct from attest and acceptance-test; do not trigger directly on CI failures before routing via flow / triage-ci."
---

# End-to-End and Race Verification

Execute or extend deterministic live-stack tests in `<tests_root>/e2e/`
(Hurl) and `<tests_root>/races/` (container fault/ordering scripts).

## Entry Contract

- Invoked during Phase-4 verification of `add-requirement`, live regression
  reproduction/verification in `fix-bug`, live failure diagnosis from
  `triage-ci`, or explicit `/e2e`.
- **Sharp boundary:** `e2e` executes and authors deterministic Hurl and
  container-race tests; `attest` binds `<kb_root>/computations/ac-*.md` and
  emits clean-tree SHA-256 receipts; `acceptance-test` runs exploratory
  stakeholder Gherkin outside OKF §10.

## Inputs to Read

- `Makefile` — `up`, `down`, `test-e2e`, and `test-races` targets.
- `<tests_root>/e2e/run.sh`, `<tests_root>/races/run.sh`, and existing `.hurl` / `.sh` scripts.
- `<kb_root>/design/edge-and-adapters.md` (`# Development control plane`) and relevant `Use Case` / `Reaction` / `Business Rule` docs.

## Authoring Rules

1. **Traceability header required (`specctl trace`):**
   - Every `.hurl` file MUST begin with `# Design: UC-..., BR-...` citing existing KB IDs.
   - Every race `.sh` script MUST declare `# @race: UC-..., BR-..., ...` citing existing KB IDs.
2. **Deterministic execution under lock:**
   - Always run through `<tests_root>/e2e/run.sh` or `<tests_root>/races/run.sh` (acquires `flock` so concurrent runs never corrupt shared clock/DB state).
   - Start each scenario by resetting state (`POST /reset`) and freezing the adjustable dev clock (`PUT /clock` with `"stopped": true`).
   - Wait for asynchronous convergence via `GET /settled` (never arbitrary `sleep` loops for normal event propagation).
   - Verify outbound mail via the local mail-catcher API (including negative assertions when notices must be suppressed) and inspect dead-letter subjects (`rejected.*`) when verifying clean processing.
   - For race scripts that pause/kill containers, always assert the exact pre-crash condition (e.g., unacknowledged consumer message count via `GET /consumers/{name}`) and restore all containers in an `EXIT` trap.

## Execution Procedure

1. Start (or rebuild after Rust code changes) the local stack:

```sh
make up
```

2. Run targeted or full suites:

```sh
make test-e2e
make test-races
```

3. When diagnosing a failure, inspect `docker compose logs <service>`, `GET /events`, `GET /settled`, and `GET /consumers/{name}` before modifying code.
4. Tear down the stack once verification and any immediately following live
   `attest` Part B run have finished (skip teardown here if `attest` Part B
   runs next in the same session):

```sh
make down
```

## Verification Gate

- Every Hurl scenario prints `E2E_OK: <path>` with exit status `0`.
- Every race script exits `0` and leaves all containers unpaused and healthy.
- `cargo run --quiet --package specctl -- trace` passes on all new `# Design:` / `@race:` tags.

## Handoff

Update or create matching `<kb_root>/computations/ac-scenario-*.md` or
`ac-race-*.md` documents via `attest`.

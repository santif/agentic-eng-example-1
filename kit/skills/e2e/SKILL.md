---
name: e2e
description: >-
  Run, diagnose, or extend deterministic end-to-end Hurl scenarios and
  container-control race scripts against the containerized local stack under
  exclusive lock. Use when verifying live multi-process behavior, HTTP gateway
  flows, asynchronous event convergence, or fault/ordering races.
---

# End-to-End and Race Verification

Execute or extend deterministic live-stack tests in `<tests_root>/e2e/`
(Hurl) and `<tests_root>/races/` (container fault/ordering scripts).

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
4. Tear down the stack once verification and live attestation finish:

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

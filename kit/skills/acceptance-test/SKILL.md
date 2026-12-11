---
name: acceptance-test
description: "Optional exploratory stakeholder Gherkin runner (invoked via flow or explicit /acceptance-test): execute or extend plain-language scenarios under <tests_root>/acceptance/ as an AI operator against the live local stack, restore clean stack state, and write an evidence report. Strictly outside OKF §10 deterministic attestation (attest) and deterministic Hurl/race gates (e2e)."
---

# Plain-Language Acceptance Testing

Run or author plain-language Gherkin scenarios under `<tests_root>/acceptance/features/`
against the running local stack and emit an evidence report under
`<tests_root>/acceptance/reports/`.

## Entry Contract

- Routed via `flow` (or optional step 3 in `add-requirement` Phase 4, or
  explicit `/acceptance-test`) only when stakeholder-level exploratory Gherkin
  validation is requested.
- Never substitute `acceptance-test` for `e2e` Hurl scenarios or `attest`
  deterministic receipts.

## Governance Boundary

- Acceptance runs executed by an AI operator are **strictly outside OKF §10
  deterministic attestation**. Never stamp `verified:` in `<kb_root>/` or treat
  an acceptance report as an attestation receipt.
- Feature files must stay in pure stakeholder language (no HTTP status codes,
  JSON wire keys, database schemas, or internal architecture jargon) while
  declaring `# Design: UC-..., BR-...` at the top for `specctl trace`.

## Inputs to Read

- `<tests_root>/acceptance/README.md`
- Target feature file(s) under `<tests_root>/acceptance/features/*.feature`
- `<kb_root>/design/edge-and-adapters.md` (gateway routes, dev tokens, and development control-plane endpoints)

## Procedure

1. **Ensure live stack is running (never run concurrently with `make test-e2e`, `make test-races`, or `make attest-all`, which share the live stack):**

```sh
make up
```

2. **Acquire exclusive clean state:** Reset via the dev control plane (`POST /reset`) and freeze the dev clock (`PUT /clock` with `"stopped": true`) before each scenario.
3. **Execute every `Given` / `When` / `Then` step through public gateways:**
   - Mint role-appropriate test tokens via `POST /tokens` and send real HTTP requests through edge gateways (never bypass gateways or mutate database rows directly).
   - Advance the frozen clock via `PUT /clock`, wait for convergence via `GET /settled`, and observe stakeholder-visible outcomes (API responses, read views, mail-catcher inbox).
4. **Emit evidence report:**
   - Write a timestamped Markdown report to `<tests_root>/acceptance/reports/<YYYYMMDD-HHMMSS>-report.md` (gitignored) listing each scenario, pass/fail status, concrete observed evidence, and any UX or business discrepancies found.
5. **Restore clean stack state:**
   - Reset dev state (`POST /reset` and unfreeze clock `DELETE /clock`) and run `make down` if the stack was started solely for this run.

## Verification Gate

- Every feature file passes `cargo run --quiet --package specctl -- trace`.
- Stack is restored clean (or torn down) with zero lingering paused containers or dirty git changes.

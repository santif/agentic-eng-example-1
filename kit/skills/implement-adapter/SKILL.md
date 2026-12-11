---
name: implement-adapter
description: "Phase-3 external I/O adapter specialist (invoked via flow -> add-requirement, fix-bug, or safe-refactor, or explicit /implement-adapter): build or harden production infrastructure transport adapters in Rust (external HTTP clients, SMTP delivery, Redis rate limiting, NATS JetStream consumers, or advisory-lock background schedulers). Not an initial entry point for open domain requests."
---

# Implement Adapter

Implement or harden production external I/O adapters in `<services_root>/`
(or promote reusable project-agnostic adapter primitives via `add-building-block`).

## Entry Contract

- Phase-3 specialist invoked via `flow` only when real external transport,
  counterparty protocol, broker, cache, or background-worker mechanics are added
  or modified.
- **Sharp boundary:** normal SQL persistence, event wire DTOs, application
  workflows, and HTTP presentation routers belong to `implement-service`;
  reusable domain-neutral adapter crates in `<kit_root>/rust/` belong to
  `add-building-block`.

## Inputs to Read

- `<kb_root>/design/edge-and-adapters.md` and `<kb_root>/design/reference-architecture.md`.
- Relevant external interface contract(s) under `<contracts_root>/external/` and ADRs under `<kb_root>/decisions/`.
- Existing adapter code in `<services_root>/crates/<context>-infra/` or `<services_root>/bins/`, plus `<kit_root>/rust/` helpers (`envcfg`, `httpkit`, `edgekit`, `natskit`, `pgkit`, `rediskit`, `mailkit`, `clock`).

## Procedure

1. **Preserve strict anti-corruption boundaries:**
   - Keep transport errors, wire status codes, timeouts, and retries inside `infra/` or binary composition roots; translate outcomes into the domain/application port's typed taxonomy.
   - Never leak external wire schemas into `domain/` or `application/`.
2. **Enforce resilience and idempotence:**
   - External HTTP writes must carry permanent deterministic instruction/idempotency identifiers and handle `Accepted`, `Declined`, `Unknown`/`Timeout`, `Unavailable`, `409 Conflict` reconciliation, and permanent `4xx` escalation per the governing ADR.
   - Outbound mail or message relays must preserve per-subject ordering, deterministic `Message-ID` / `Nats-Msg-Id` deduplication, bounded exponential backoff, and non-blocking dead-lettering (`rejected.<context>.<topic>`) on malformed inputs.
   - Background schedulers and relays must coordinate under PostgreSQL advisory locks (`pgkit`) and handle graceful `SIGTERM` shutdown.
   - Remote key/JWKS or auth fetches must use single-flight deduplication, cache TTL, and post-failure cooldown.
3. **Configuration and secrets hygiene:**
   - Read every setting at startup through `<kit_root>/rust/envcfg` with fail-fast validation; wrap credentials in `SecretString` so secrets never reach logs or debug output.
   - Document EVERY newly introduced `envcfg` variable in the `# Runtime configuration` table of `<kb_root>/design/reference-architecture.md` (enforced by `specctl invariants`). When editing `<kb_root>/design/reference-architecture.md` and refreshing `generated.at`, remove stale `verified:` entries (`verified.at <= generated.at`) and reset `status: stable` to `status: draft` if no valid `human:` stamp remains.
4. **Update dev simulators (if applicable):**
   - If an external HTTP protocol changed, mirror the protocol change in any local dev simulator binary (excluded from production Docker stages).
5. **Write deterministic adapter tests:**
   - Cover success, timeout/unavailable, conflict reconciliation, permanent failure escalation, retry backoff, and dead-letter behavior with local mock servers or unit tests.

## Verification Gate

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
cargo run --quiet --package specctl -- invariants
```

## Handoff

If adapter changes affect cross-process fault recovery or ordering, add or
update a deterministic race test via `e2e` / `attest`.

---
name: implement-service
description: "Phase-3 service specialist (invoked via flow -> add-requirement after design-domain, or via fix-bug / safe-refactor, or explicit /implement-service): wire Rust application ports and workflows, forward-only SQL migrations and persistence/event DTOs, HTTP presentation and edge policy, binaries, and fast zero-container in-memory + golden-sample tests under <services_root>/. Do not trigger as initial entry point for open requests before routing via flow."
---

# Implement Service

Project verified `<context>-domain` logic and `<contracts_root>/` specifications
across `<context>-application`, `<context>-infra`, `<context>-presentation`,
service binaries, and fast zero-container integration tests.

## Entry Contract

- Phase-3 specialist orchestrated via `flow` (`add-requirement`, `fix-bug`, or
  `safe-refactor`) once `<kb_root>/`, `<contracts_root>/`, and
  `<context>-domain` are settled.
- **Sharp boundary:** pure domain invariants belong to `design-domain`; external
  network transport resilience (HTTP counterparty clients, SMTP relays, Redis
  rate-limiters, NATS pull consumers, advisory-lock schedulers) belongs to
  `implement-adapter`.

## Inputs to Read

- `<kb_root>/design/translation-guide.md` — crate projection, `@implements` rules, and in-memory vs production adapter boundaries.
- `<kb_root>/design/data-model-standards.md` — zero `json`/`jsonb` rule, stage `CHECK` constraints, forward-only migrations, and `sqlx::query_as`.
- `<kb_root>/design/reference-architecture.md` — binary topology and `# Runtime configuration` env table.
- Updated `<services_root>/crates/<context>-domain/` and `<contracts_root>/`.

## Layer-by-Layer Procedure

Execute in dependency order, keeping `//! @implements ...` updated on every
Rust module under `<services_root>/`:

1. **Application (`<services_root>/crates/<context>-application/`):**
   - Define or update explicit port traits (`Send + Sync`) matching `# Required inputs` and canonical request fingerprints matching `<contracts_root>/data/<context>.yaml`.
   - Implement command, query, scheduled-action, and reaction handlers using `<kit_root>/rust/workflow` (`command::once`, `reaction::once`, `commit::attempt`) and pure port traits from `<kit_root>/rust/`.
   - Never depend on `<context>-infra`, `<context>-presentation`, `sqlx`, `axum`, or `serde`.
2. **Persistence migrations and Infra (`<services_root>/migrations/<context>/`, `<services_root>/crates/<context>-infra/`):**
   - If the relational schema changes, add a **new forward-only migration** `NNNN_<description>.sql` (never edit an already-applied migration) and register it in the migrator binary.
   - Use strictly typed relational columns (ZERO `json`/`jsonb` domain columns), explicit `CHECK` and `UNIQUE` constraints, and explicit column-list SQL via `sqlx::query_as`.
   - Update store row mapping and isolated wire event DTOs matching `<contracts_root>/events/`.
3. **Presentation and Edge (`<services_root>/crates/<context>-presentation/`, gateway binaries):**
   - Wire HTTP routes, strict DTOs (`#[serde(deny_unknown_fields)]`, `skip_serializing_if = "Option::is_none"`), and refusal priority mappers matching `<contracts_root>/http/` and `<contracts_root>/refusals.yaml` byte for byte.
   - Confirm edge gateway policy embeds or loads the updated `<contracts_root>/edge.yaml`.
4. **Fast zero-container in-memory & golden-sample tests:**
   - Update centralized golden-sample round-trip tests so 100% of `<contracts_root>/samples/manifest.json` decodes, projects from domain values, and re-encodes without diff.
   - Update or extend the zero-container in-memory multi-context test suite covering end-to-end HTTP commands, event reactions, cross-cutting general rules (`BR-<general_code>-*` such as request idempotence and requester isolation across every endpoint), refusal priorities, and optimistic-concurrency/reordering scenarios.
5. **Binaries, Deployment, Dev Control Plane, and Runtime Docs (`<services_root>/bins/`, `compose.yaml`, `Dockerfile`, `Makefile`, `<kb_root>/design/reference-architecture.md`):**
   - Wire new handlers, subscriptions, or routes in context binaries; when adding a new persistence table, durable consumer, role, or production binary, update the dev control plane (`/reset` truncation, `/settled` quiescence probes, `/tokens` roles) and register new production image targets in `Dockerfile` and `Makefile`.
   - Keep `[invariants].dev_only_features` and `[invariants].dev_only_binaries` (declared in `project.toml`) strictly excluded from production Dockerfile stages, keep localhost-only ports and restart policies in `compose.yaml`, and document every `envcfg` variable in `<kb_root>/design/reference-architecture.md` (stripping stale `verified:` entries and resetting `status: stable` to `status: draft` whenever refreshing `generated.at`).

## Verification Gate

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
cargo run --quiet --package specctl -- contracts check
cargo run --quiet --package specctl -- trace
cargo run --quiet --package specctl -- invariants
```

## Handoff

Invoke `implement-adapter` if real external I/O transport mechanics changed;
otherwise proceed to `attest` and `e2e`.

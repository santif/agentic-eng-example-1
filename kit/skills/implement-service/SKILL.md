---
name: implement-service
description: >-
  Implement or update Rust application ports and workflows, forward-only
  normalized SQL migrations and persistence/event adapters, HTTP presentation
  and edge policy, binary wiring, and fast zero-container in-memory workflow and
  contract golden-sample tests under <services_root>/. Use after design-domain.
---

# Implement Service

Project verified `<context>-domain` logic and `<contracts_root>/` specifications
across `<context>-application`, `<context>-infra`, `<context>-presentation`,
service binaries, and fast zero-container integration tests.

## Inputs to Read

- `<kb_root>/design/translation-guide.md` — crate projection, `@implements` rules, and in-memory vs production adapter boundaries.
- `<kb_root>/design/data-model-standards.md` — zero `json`/`jsonb` rule, stage `CHECK` constraints, forward-only migrations, and `sqlx::query_as`.
- `<kb_root>/design/reference-architecture.md` — binary topology and `# Runtime configuration` env table.
- Updated `<services_root>/crates/<context>-domain/` and `<contracts_root>/`.

## Layer-by-Layer Procedure

Execute in dependency order, keeping `//! @implements ...` updated on every
Rust module under `<services_root>/`:

1. **Application (`<services_root>/crates/<context>-application/`):**
   - Define or update explicit port traits (`Send + Sync`) matching `# Required inputs` and canonical request fingerprints matching `contracts/data/<context>.yaml`.
   - Implement command, query, scheduled-action, and reaction handlers using `kit/rust/workflow` (`command::once`, `reaction::once`, `commit::attempt`) and pure port traits from `kit/rust/`.
   - Never depend on `<context>-infra`, `<context>-presentation`, `sqlx`, `axum`, or `serde`.
2. **Persistence migrations and Infra (`<services_root>/migrations/<context>/`, `<services_root>/crates/<context>-infra/`):**
   - If the relational schema changes, add a **new forward-only migration** `NNNN_<description>.sql` (never edit an already-applied migration) and register it in the migrator binary.
   - Use strictly typed relational columns (ZERO `json`/`jsonb` domain columns), explicit `CHECK` and `UNIQUE` constraints, and explicit column-list SQL via `sqlx::query_as`.
   - Update store row mapping and isolated wire event DTOs matching `contracts/events/`.
3. **Presentation and Edge (`<services_root>/crates/<context>-presentation/`, gateway binaries):**
   - Wire HTTP routes, strict DTOs (`#[serde(deny_unknown_fields)]`, `skip_serializing_if = "Option::is_none"`), and refusal priority mappers matching `contracts/http/` and `contracts/refusals.yaml` byte for byte.
   - Confirm edge gateway policy embeds or loads the updated `contracts/edge.yaml`.
4. **Fast zero-container in-memory & golden-sample tests:**
   - Update centralized golden-sample round-trip tests so 100% of `contracts/samples/manifest.json` decodes, projects from domain values, and re-encodes without diff.
   - Update or extend the zero-container in-memory multi-context test suite covering end-to-end HTTP commands, event reactions, cross-cutting general rules (`BR-<general_code>-*` such as request idempotence and requester isolation across every endpoint), refusal priorities, and optimistic-concurrency/reordering scenarios.
5. **Binaries, Deployment, and Runtime Docs (`<services_root>/bins/`, `compose.yaml`, `Dockerfile`, `<kb_root>/design/reference-architecture.md`):**
   - Wire new handlers, subscriptions, or routes in context binaries.
   - Keep `dev-clock` and dev binaries strictly excluded from production Dockerfile stages, keep localhost-only ports and restart policies in `compose.yaml`, and document every `envcfg` variable in `<kb_root>/design/reference-architecture.md` (stripping stale `verified:` entries and resetting `status: stable` to `status: draft` whenever refreshing `generated.at`).

## Verification Gate

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run --quiet --package specctl -- contracts check
cargo run --quiet --package specctl -- trace
cargo run --quiet --package specctl -- invariants
```

## Handoff

Invoke `implement-adapter` if real external I/O transport mechanics changed;
otherwise proceed to `attest` and `e2e`.

---
name: port-to-services
description: >-
  Translate verified Gleam design changes layer by layer into production Rust
  crates under services/ (domain with by-name test parity, application,
  relational SQL migrations and infra, presentation and gateway policy,
  binaries, compose, and env documentation). Use after design-workflow passes.
---

# Port to Services

Mechanically project the verified `<design_root>/` slice into `<services_root>/`
layer by layer, preserving 100% behavioral parity and crate boundary isolation.

## Inputs to Read

- `<kb_root>/design/translation-guide.md` — module projection, idioms, and permitted deliberate differences.
- `<kb_root>/design/data-model-standards.md` — zero `json`/`jsonb` rule, stage `CHECK` constraints, migrations, and `sqlx::query_as`.
- `<kb_root>/design/reference-architecture.md` — binary topology and `# Runtime configuration` env table.
- Updated `<design_root>/src/<context>/`, `<design_root>/test/<context>/domain/`, and `<contracts_root>/`.

## Layer-by-Layer Procedure

Execute in dependency order, keeping `//! @implements ...` updated on every
Rust module under `<services_root>/`:

1. **Domain (`services/crates/<context>-domain/`):**
   - Port types, smart constructors, pure derivations, and `decide` functions with zero I/O, zero `async`, and zero `serde`/infra deps.
   - Port EVERY domain unit test from `design/test/<context>/domain/*_test.gleam` with **exact matching `fn <name>()` names** (`specctl trace` enforces 100% by-name parity!).
2. **Application (`services/crates/<context>-application/`):**
   - Port traits (`Send + Sync`, futures returning `Send`) and handlers using `kit/rust/workflow` (`command::once`, `reaction::once`, `commit::attempt`).
   - Never depend on `<context>-infra`, `<context>-presentation`, `sqlx`, `axum`, or `serde`.
3. **Persistence migrations and Infra (`services/migrations/<context>/`, `services/crates/<context>-infra/`):**
   - If the relational schema changes, add a **new forward-only migration** `NNNN_<description>.sql` (never edit an already-applied migration!).
   - Use strictly typed relational columns (ZERO `json`/`jsonb` columns), explicit `CHECK` constraints, `UNIQUE` constraints, and explicit column-list SQL via `sqlx::query_as`.
   - Update store row mapping, canonical request fingerprints (matching `contracts/data/<context>.yaml`), and isolated event DTOs (with golden sample roundtrip unit tests).
4. **Presentation and Edge (`services/crates/<context>-presentation/`, gateway crates):**
   - Port HTTP routes, DTOs (`skip_serializing_if = "Option::is_none"`), and refusal mappers matching `contracts/http/`, `contracts/refusals.yaml`, and golden sample tests byte for byte.
   - Confirm edge gateway policy embeds or loads the updated `contracts/edge.yaml`.
5. **Binaries, Deployment, and Runtime Docs (`services/bins/`, `compose.yaml`, `Dockerfile`, `<kb_root>/design/reference-architecture.md`):**
   - Wire new handlers, subscriptions, or routes in context binaries.
   - Keep `dev-clock` and dev binaries strictly excluded from production Dockerfile stages, keep localhost-only ports and restart policies in `compose.yaml`, and document every `envcfg` variable in `<kb_root>/design/reference-architecture.md`. If `<kb_root>/design/reference-architecture.md` is edited and its `generated.at` is refreshed, remove stale `verified:` entries (`verified.at <= generated.at`) and reset `status: stable` to `status: draft` if no valid `human:` stamp remains.

## Verification Gate

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run --quiet --package specctl -- trace
cargo run --quiet --package specctl -- invariants
```

## Handoff

Invoke `implement-adapter` if real external adapters changed; otherwise proceed
to `attest` and `e2e`.

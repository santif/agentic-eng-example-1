---
name: design-workflow
description: >-
  Implement pure domain decisions, ports, application workflows, event
  reactions, in-memory adapters, HTTP/event DTOs, and Gleam tests from KB
  # Examples and shared fixtures. Use after design-types to make new or
  changed requirements executable in design/.
---

# Design Workflow

Implement executable behavior and comprehensive tests in `<design_root>/`
following strict layer separation (`domain` -> `application` -> `infra` / `presentation`).

## Inputs to Read

- Affected KB docs: `rules/`, `use-cases/`, `reactions/`, `events/`.
- Updated `<contracts_root>/` specs (`http/*.openapi.yaml`, `events/*.schema.json`, `refusals.yaml`, `samples/`).
- `<kb_root>/design/modeling-guide.md` and `<kb_root>/design/reference-architecture.md`.
- Existing context root `<design_root>/src/<context>.gleam` and layer modules under `<design_root>/src/<context>/`.

## Procedure

1. **Pure domain decisions (`src/<context>/domain/`):**
   - Implement `decide` / transition / derivation functions taking current state, inputs, and explicit timestamps (`timekit`).
   - Use error accumulation when `x-spec-validation-mode: accumulate` and short-circuiting when `short-circuit`.
   - Enforce deterministic refusal evaluation priority matching the Use Case `# Refusal outcomes`.
2. **Application layer (`src/<context>/application/`):**
   - Keep explicit port records in `ports.gleam` matching `# Required inputs`.
   - Implement command, scheduled-action, query, and reaction handlers via `kit/gleam/workflow` (`load -> decide -> commit`, idempotence journal with canonical SHA-256 request fingerprint, `handled_events` deduplication, outbox recording).
   - Never import `infra` or `presentation` from `application`.
3. **In-memory infrastructure (`src/<context>/infra/`):**
   - Update in-memory stores (`memstore`), event serializers/deserializers matching `contracts/events/`, and scripted external counterparties.
   - Keep publisher and consumer DTO modules isolated per context.
4. **Presentation & context root (`src/<context>/presentation/`, `src/<context>.gleam`):**
   - Wire HTTP routes, request/response DTOs, and refusal mappers matching `contracts/http/`, `contracts/refusals.yaml`, and golden samples byte for byte.
   - Expose or update named entrypoints on `src/<context>.gleam`.
5. **Annotations and tests (`test/`):**
   - Add/update `//// @implements ...` on every touched source module.
   - Add domain unit tests in `test/<context>/domain/*_test.gleam` covering EVERY `# Examples` row of every new/modified rule using clear, portable snake_case test names (remember `specctl trace` enforces by-name parity in Rust!).
   - Update `test/contract_test.gleam` (if new golden samples were added), `test/blackbox/`, and `test/fault_ordering/` (if concurrency/reordering behavior changed).

## Verification Gate

```sh
make gleam-check
cargo run --quiet --package specctl -- contracts check
```

## Handoff

Proceed to `port-to-services` to mechanically translate the verified Gleam
design into production Rust crates and binaries.

---
name: design-domain
description: >-
  Model or update Domain Modeling Made Functional (DMMF) types, stage-typed
  aggregates, smart constructors, pure derivations, and synchronous decide
  functions in Rust (<services_root>/crates/<context>-domain/) with @implements
  traceability headers and unit tests covering every KB # Examples row.
---

# Design Domain

Translate classified `Noun Concept` definitions and governing `Business Rule`
specifications from `<kb_root>/` directly into pure algebraic Rust modules under
`<services_root>/crates/<context>-domain/`.

## Inputs to Read

- `project.toml` — `services_root` and bounded contexts.
- `<kb_root>/design/modeling-guide.md` and `<kb_root>/design/translation-guide.md` — taxonomy-to-DMMF mapping and Rust layer idioms.
- Affected `Noun Concept` docs (`x-spec-concept-kind`, `x-spec-owner-context`, `# Stage properties`) and governing `Business Rule`, `Use Case`, and `Reaction` docs.
- Existing Rust domain modules under `<services_root>/crates/<context>-domain/`.

## Procedure

1. **Work strictly inside one bounded context at a time:**
   - Context domain crates never depend on another context's crates (`specctl invariants` enforces crate isolation).
   - Concepts with `x-spec-owner-context: shared` receive local types inside each owning context.
2. **Map `x-spec-concept-kind` mechanically to Rust ADTs:**
   - `identifier`, `measure`, `temporal` -> newtype `struct` with private inner field, smart constructor (`parse` / `new`) enforcing `x-spec-rule-scope: value` rules, and pure accessors.
   - `composite`, `part` -> typed `struct`.
   - `choice`, `category` -> exhaustive `enum`.
   - Lifecycle `subject` -> distinct per-stage struct variants wrapped in one aggregate `enum`, making illegal states unrepresentable.
3. **Implement pure derivations and `decide` transitions:**
   - Keep `domain` 100% pure and synchronous: zero I/O, zero `async`, zero `serde`, zero database/broker/HTTP dependencies.
   - Pass explicit timestamps (`chrono::DateTime<Utc>`) and calendar dates (`chrono::NaiveDate`).
   - Use whole integer units for money/measures and exact rational arithmetic where intermediate precision is specified.
   - Enforce error accumulation where `x-spec-validation-mode: accumulate` and short-circuiting where `short-circuit`, matching `# Refusal outcomes` priority order.
4. **Maintain traceability and exhaustive `# Examples` tests:**
   - Declare every implemented rule, use case, reaction, or ADR in top module doc comments: `//! @implements BR-...`.
   - Add unit tests in `<services_root>/crates/<context>-domain/` covering **every `# Examples` row** of every new or updated context-owned `Business Rule` (`specctl trace` verifies domain rule coverage and the `# Examples` unit-test floor).

## Verification Gate

```sh
cargo test --package <context>-domain
cargo clippy --package <context>-domain --all-targets -- -D warnings
```

## Handoff

Proceed to `implement-service` to wire application workflows, persistence/event
adapters, HTTP presentation, and fast in-memory + golden-sample tests.

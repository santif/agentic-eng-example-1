---
name: design-types
description: >-
  Model or update Domain Modeling Made Functional (DMMF) types in the Gleam
  functional reference (design/) from classified KB Noun Concepts and add
  @implements traceability headers. Use before implementing workflows when
  concepts, stages, or value constraints change.
---

# Design Types

Translate classified `Noun Concept` definitions from `<kb_root>/concepts/` into
pure algebraic types in `<design_root>/src/<context>/domain/`.

## Inputs to Read

- `project.toml` — `design_root` and bounded contexts.
- `<kb_root>/design/modeling-guide.md` — taxonomy-to-DMMF mapping table.
- Affected `Noun Concept` docs (`x-spec-concept-kind`, `x-spec-owner-context`, `# Stage properties`) and governing `value`/`structure` `Business Rule` docs.
- Existing Gleam domain modules under `<design_root>/src/<context>/domain/`.

## Procedure

1. **Work strictly inside one bounded context at a time:**
   - Contexts never import another context's modules (`architecture_test.gleam` enforces isolation).
   - Concepts with `x-spec-owner-context: shared` receive local types inside each owning context.
2. **Map `x-spec-concept-kind` mechanically:**
   - `identifier`, `measure`, `temporal` -> `pub opaque type` with a smart constructor (`parse` / `new`) enforcing `x-spec-rule-scope: value` rules and pure accessor(s).
   - `composite`, `part` -> typed Gleam record (`pub type ... { ... }`).
   - `choice`, `category` -> exhaustive Gleam custom sum type (`pub type ... { VariantA | VariantB }`).
   - Lifecycle `subject` -> distinct per-stage record types wrapped in one aggregate union, making illegal states unrepresentable.
3. **Preserve domain purity:**
   - Zero I/O, zero JSON serialization, zero persistence or HTTP imports inside `domain/`.
   - Use whole integer units for money/measures and exact rational arithmetic where intermediate precision is specified.
4. **Maintain traceability annotations:**
   - Declare every implemented rule, use case, reaction, or ADR in the top module doc comment: `//// @implements BR-...`.
5. **Add unit tests for smart constructors and invariants:**
   - Write boundary tests in `<design_root>/test/<context>/domain/*_test.gleam` matching every `# Examples` row of `value`/`structure` rules.

## Verification Gate

```sh
make gleam-check
```

Confirm both `layer_and_context_boundaries_test` and
`traceability_and_kb_coverage_test` pass with zero violations.

## Handoff

Proceed to `design-workflow` to wire decisions, ports, application handlers,
in-memory infra, HTTP/event DTOs, and end-to-end reference tests.

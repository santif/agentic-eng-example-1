---
name: assess-impact
description: >-
  Analyze a proposed requirement or change in read-only mode by querying the
  knowledge bundle graph and specctl traceability report, classifying the
  change, and producing a bounded slice impact map. Use before editing any
  layer so subsequent skills load only the relevant contexts and files.
---

# Assess Impact

Perform a strictly read-only impact analysis before any edits are made.

## Inputs to Read

1. `project.toml` — configured bounded contexts, codes, root paths, and invariants.
2. `<kb_root>/index.md`, `<kb_root>/contexts/index.md`, `<kb_root>/rules/index.md`,
   `<kb_root>/use-cases/index.md`, `<kb_root>/requirements/index.md`, and
   `<kb_root>/computations/index.md`.
3. Generate or refresh the traceability index:

```sh
cargo run --quiet --package specctl -- trace
```

Inspect `target/traceability.json` for existing IDs related to the request.

## Procedure

1. **Locate owning bounded context(s):** Identify which context(s) own the
   relevant concepts, rules, operations, and events. Load ONLY the documents
   in those context slices (do not read unrelated contexts).
2. **Classify the change:** Mark every applicable category:
   - New or updated `Noun Concept`
   - New or updated `Business Rule` (definitional vs behavioral; scope)
   - New or updated `Use Case`, `Reaction`, `Event`, or `Requirement`
   - New bounded context or boundary change
   - Architectural decision or design-guide change
   - Contract change (HTTP OpenAPI, event JSON Schema, refusal, edge policy, relational data schema, fixtures)
   - Persistence schema migration required (yes/no)
   - External adapter or runtime environment variable change (yes/no)
   - Cross-context timing/concurrency race impact (yes/no)
3. **Check invariants and boundaries:** Confirm whether the change can stay
   within one bounded context and whether any refusal codes, idempotence
   fingerprints, or existing test fixtures are affected.
4. **Produce the bounded impact map:** Output a concise structured report with:
   - Affected contexts and candidate new/modified specification IDs (`BR-*`, `UC-*`, `*-R*`, `FR-*`, `ADR-*`, `AC-*`).
   - Exact files to create or update per layer (`kb`, `contracts`, `design`, `services`, `tests`, `kit`).
   - Ordered list of skills to invoke next.
   - Open ambiguities or business decisions requiring confirmation before editing.

## Constraints

- **Strictly read-only:** Do not create, modify, or delete repository files (aside from `target/traceability.json` emitted by `specctl trace`).
- Never guess unstated business rules or boundary values; flag them explicitly in open questions.

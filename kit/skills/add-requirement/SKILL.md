---
name: add-requirement
description: >-
  Orchestrate a new requirement or behavior change end to end across the
  knowledge bundle, machine-readable contracts, executable functional design,
  production services, verification suites, and deterministic attestation with
  human checkpoints between phases. Use when adding or modifying domain
  behavior across multiple layers of the repository.
---

# Add Requirement

Orchestrate a business requirement from discovery to verified delivery using
the repository's specialized skills, without ad-hoc edits outside the skill
chain.

## Bootstrap

Read before starting:

- `project.toml` — bounded contexts, short codes, topic tags, root paths, and purity guards.
- `AGENTS.md` — workspace layout, build commands, and repository rules.
- `<kb_root>/index.md` and `<kb_root>/CONVENTIONS.md` — bundle structure and identifier conventions.

## Phase Chain and Checkpoints

Execute phases strictly in order. Never skip a phase gate, and pause at human
checkpoints when introducing breaking contracts, new contexts, new ADRs, or
ambiguous domain semantics.

### Phase 0 — Impact Analysis (read-only)

1. Run `assess-impact` to classify the requirement, locate affected bounded
   contexts and specification IDs via `specctl trace`, and draft a bounded
   impact plan listing exact files and skills to invoke.
2. Confirm scope and any open domain questions before editing files.

### Phase 1 — Knowledge Bundle (`<kb_root>/`)

Invoke only the KB skills needed by the impact map:

- `define-context` — if adding a bounded context or changing context boundaries.
- `record-decision` — if an architectural trade-off or invariant needs an ADR or design guide update.
- `model-concept` — for new or changed `Noun Concept` documents.
- `write-rule` — for new or updated atomic `Business Rule` documents with boundary `# Examples`.
- `model-operation` — for `Use Case`, `Reaction Catalog`, `Event Catalog`, and `Requirement Set` updates (closing bidirectional traceability).

**Gate:**

```sh
cargo run --quiet --package specctl -- okf check
cargo run --quiet --package specctl -- profile check
```

Pause for confirmation if the specification introduces new public APIs, new
events, or new architectural decisions.

### Phase 2 — Contracts and Fixtures (`<contracts_root>/`, `<tests_root>/fixtures/`)

- Run `sync-contracts` to update HTTP OpenAPI specs, event JSON Schemas,
  `refusals.yaml`, `edge.yaml`, relational data contracts, golden samples, and
  shared test fixtures.

**Gate:**

```sh
cargo run --quiet --package specctl -- contracts check
```

### Phase 3 — Executable Functional Design (`<design_root>/`)

- Run `design-types` to model or evolve DMMF types and `@implements` tags.
- Run `design-workflow` to implement pure decision logic, ports, workflows,
  in-memory adapters, HTTP/event presentation, and unit/blackbox/fault tests
  covering every `# Examples` row.

**Gate:**

```sh
make gleam-check
cargo run --quiet --package specctl -- contracts check
```

### Phase 4 — Production Services (`<services_root>/`)

- If a reusable project-agnostic primitive is required first, run `add-building-block`.
- Run `port-to-services` to translate layer by layer (`domain` with 100% by-name
  domain test parity -> `application` -> relational migration & `infra` ->
  `presentation` & gateway -> binaries/compose/env documentation).
- Run `implement-adapter` if real external I/O adapters (HTTP client, SMTP,
  Redis, JetStream, scheduler) are added or modified.

**Gate:**

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run --quiet --package specctl -- trace
cargo run --quiet --package specctl -- invariants
```

### Phase 5 — Verification, Attestation, and Review

1. Run `attest` to bind every new or updated `# Examples` row in the rule
   executor and update/add `<kb_root>/computations/*.md`.
2. Run `e2e` to update or extend Hurl scenarios (and deterministic race scripts
   when fault or ordering semantics change) and execute them against the local
   stack.
3. Optionally run `acceptance-test` for plain-language stakeholder Gherkin
   validation (strictly outside OKF attestation).
4. Run `check-drift` to verify zero unintended divergence across all layers.
5. Run `review-change` as the final pre-merge gate (`make check`, including
   `specctl check`).
6. Commit clean changes and run `attest` verification/stamping on the clean
   commit so deterministic receipts match `HEAD` with `git_dirty = false`.
7. Optionally invoke `okf-verify` when a human reviewer is ready to sign off
   `human:<id>` and promote reviewed documents to `status: stable`.

## Completion Criteria

- Every touched layer passed its own gate and was modified through its owning skill.
- `make check` and `specctl check` exit `0` with zero errors.
- No manual edits sit outside the skill chain, and no domain vocabulary leaked into `kit/`.

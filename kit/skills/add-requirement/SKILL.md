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

Execute phases strictly in order. Never skip a phase gate.

**Three human checkpoints are ALWAYS MANDATORY** — stop and wait for explicit
human approval at each one (even for additive or non-breaking changes):

1. **Checkpoint 1 — After Phase 0 (`assess-impact`):** before editing any file.
2. **Checkpoint 2 — After Phase 1 (Knowledge Bundle):** after `okf check` and
   `profile check` pass, before editing contracts, design, or services.
3. **Checkpoint 3 — Before Final Commit (in Phase 5):** after `attest`
   preparation, `e2e`, `check-drift`, and `review-change` pass, before
   committing changes and running clean-tree attestation + stamping.

At each checkpoint, report which skill performed each step/change, any gaps
observed, and open decisions before continuing.

### Phase 0 — Impact Analysis (read-only)

1. Run `assess-impact` to classify the requirement, locate affected bounded
   contexts and specification IDs via `specctl trace`, and draft a bounded
   impact plan listing exact files and skills to invoke.
2. **MANDATORY CHECKPOINT 1:** Stop before modifying any file. Present the
   bounded impact map, scope assumptions, and skill chain, and wait for human
   confirmation.

### Phase 1 — Knowledge Bundle (`<kb_root>/`)

Invoke only the KB skills needed by the impact map:

- `define-context` — if adding a bounded context or changing context boundaries.
- `record-decision` — if an architectural trade-off or invariant needs an ADR or design guide update.
- `model-concept` — for new or changed `Noun Concept` documents.
- `write-rule` — for new or updated atomic `Business Rule` documents with boundary `# Examples`.
- `model-operation` — for `Use Case`, `Reaction Catalog`, `Event Catalog`, and `Requirement Set` updates (closing bidirectional traceability).

Whenever any KB skill edits an existing KB document and refreshes
`generated.at`, it MUST strip stale `verified:` entries (`verified.at <=
generated.at`) and reset `status: stable` to `status: draft` if no valid
`human:` stamp remains.

**Gate:**

```sh
cargo run --quiet --package specctl -- okf check
cargo run --quiet --package specctl -- profile check
```

**MANDATORY CHECKPOINT 2:** Stop after the KB gate passes. Present every KB
change grouped by skill and wait for human confirmation before modifying
contracts, design, or services.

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

### Phase 5 — Verification, Review, and Attestation

1. **Prepare attestation (`attest` — preparation only, no commit or stamping
   yet):** bind every new or updated `# Examples` row in the deterministic rule
   executor, update/add `<kb_root>/computations/*.md` (stripping stale
   `verified:` entries when refreshing `generated.at`), and verify rules
   locally against a temporary receipts directory.
2. **End-to-end and race verification (`e2e`):** update or extend Hurl
   scenarios (and deterministic race scripts when fault or ordering semantics
   change) and execute them against the local stack.
3. **Optional stakeholder acceptance (`acceptance-test`):** run plain-language
   Gherkin validation (strictly outside OKF attestation).
4. **Cross-layer drift audit (`check-drift`):** audit alignment across all
   layers and remediate any genuine divergence (re-running affected checks and
   updating `attest` preparation if rules or examples changed).
5. **Pre-commit four-layer review (`review-change`):** run the final pre-merge
   checklist and full Definition of Done gate (`make check`, including
   `specctl check`).
6. **MANDATORY CHECKPOINT 3 (before final commit):** Stop before committing.
   Present the complete diff summary grouped by skill, verification results,
   and any observed skill gaps, and wait for human approval.
7. **Final commit, clean-tree attestation, and stamping (`attest`
   finalization):** only after Checkpoint 3 approval:
   - Commit the clean changes.
   - Run full clean-tree attestation (`make attest-all`) and
     `specctl attest verify --strict-commit --stamp` (replaces prior
     `process:specctl-attester` stamps while preserving valid `human:` stamps).
   - If `--stamp` updated `verified:` entries in `<kb_root>/`, commit the
     renewed stamps, regenerate final clean receipts bound to `HEAD`, and
     confirm `specctl attest verify --strict-commit` passes with
     `git_dirty = false`.
8. **Optional human verification (`okf-verify`):** when a human reviewer is
   ready to sign off `human:<id>` and promote reviewed documents to
   `status: stable`.

## Completion Criteria

- Every touched layer passed its own gate and was modified through its owning skill.
- `make check` and `specctl check` exit `0` with zero errors.
- No manual edits sit outside the skill chain, and no domain vocabulary leaked into `kit/`.

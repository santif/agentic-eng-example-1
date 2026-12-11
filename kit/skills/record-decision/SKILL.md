---
name: record-decision
description: "Phase-1 KB architecture specialist (invoked via flow -> add-requirement or safe-refactor, or explicit /record-decision): author or supersede an Architecture Decision Record (ADR) in <kb_root>/decisions/ or update a Design Guide in <kb_root>/design/. Do not use as initial entry point for open requests before routing via flow."
---

# Record Decision

Document architectural decisions in `<kb_root>/decisions/` and technical design
standards in `<kb_root>/design/`.

## Entry Contract

- Phase specialist orchestrated via `flow` (`add-requirement` or `safe-refactor`)
  once impact scope is confirmed, unless explicitly invoked by name.
- For domain vocabulary use `model-concept`; for business invariants use
  `write-rule`; for commands/reactions/events use `model-operation`.

## Inputs to Read

- `project.toml` and `<kit_root>/kb-profile/profile.toml` — allowed tags, `ADR-<NNNN>` ID rule, required sections (`Context`, `Decision`, `Consequences`).
- `<kb_root>/decisions/index.md` — determine the next 4-digit ID `ADR-<NNNN>`.
- `<kb_root>/design/index.md` and affected design guides (`modeling-guide.md`, `reference-architecture.md`, `translation-guide.md`, `data-model-standards.md`, `edge-and-adapters.md`).

## Procedure

1. **Allocate `ADR-<NNNN>`:** Choose the next sequential 4-digit ID and create
   `<kb_root>/decisions/adr-<nnnn>-<slug>.md`.
2. **Write canonical frontmatter and sections:**
   - `type: Architecture Decision`, `title: "ADR-<NNNN> <Short title>"`, `description`, `tags` (affected contexts + `decision` + relevant topic tags), `status: draft`, `generated: { by: "...", at: "<RFC3339>" }`, `x-spec-id: ADR-<NNNN>`.
   - Required sections:
     - `# Context` — problem statement, constraints, and forces.
     - `# Decision` — concrete, enforceable choice and scope boundaries.
     - `# Consequences` — positive trade-offs, costs, and verification mechanisms.
3. **Superseding an earlier ADR (if applicable):**
   - Set `status: deprecated` and `superseded_by: "<relative-path-to-new-adr>"` on the replaced ADR rather than deleting history.
4. **Update design guides, stamps, and indexes:**
   - Link the new ADR from `<kb_root>/decisions/index.md` and from the `# Resolved architectural decisions` section of `<kb_root>/design/modeling-guide.md`.
   - Update any affected `Design Guide` under `<kb_root>/design/` (refreshing its `generated.at`).
   - Whenever editing any existing KB document (ADR or `Design Guide`) and refreshing `generated.at`, remove every stale `verified:` entry (`verified.at <= generated.at`, i.e., drop the old `verified:` block) and reset `status: stable` to `status: draft` if no valid `human:` stamp remains; otherwise `okf check` fails and `okf stamp` refuses to re-stamp. Never manually fabricate `verified:` or set `status: stable`.
   - Prepend a concise entry to `<kb_root>/log.md`.

## Verification Gate

```sh
cargo run --quiet --package specctl -- okf check
cargo run --quiet --package specctl -- profile check
```

## Handoff

Ensure implementing modules cite `ADR-<NNNN>` in `@implements` headers where
relevant (`design-domain`, `implement-service`, or `implement-adapter`).

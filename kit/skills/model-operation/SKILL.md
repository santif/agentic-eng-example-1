---
name: model-operation
description: "Phase-1 KB specialist (invoked via flow -> add-requirement or explicit /model-operation): create or update Use Case, Reaction Catalog, Event Catalog, and Requirement Set documents in <kb_root>/ with stage behavior matrices and closed bidirectional traceability. Do not trigger directly as initial entry point for open requests before routing via flow."
---

# Model Operation

Author or update behavioral specifications in `<kb_root>/use-cases/`,
`<kb_root>/reactions/`, `<kb_root>/events/`, and `<kb_root>/requirements/`.

## Entry Contract

- Phase-1 Knowledge Bundle specialist orchestrated by `add-requirement` after
  `flow` + `assess-impact` approval (unless explicitly named by the user).
- If a request spans contracts or Rust implementation, route via `flow` first so
  `sync-contracts`, `design-domain`, `implement-service`, and `attest` run in
  order.

## Inputs to Read

- `project.toml` — bounded contexts, codes, `has_http`, `publishes_events`, and `topic_tags`.
- `<kit_root>/kb-profile/profile.toml` — allowed `operation_kinds`, `triggers`, `validation_modes`, required extensions, and required sections.
- `<kb_root>/CONVENTIONS.md`, `<kb_root>/use-cases/index.md`, `<kb_root>/reactions/index.md`, `<kb_root>/events/index.md`, and `<kb_root>/requirements/index.md`.
- Affected rules under `<kb_root>/rules/` and concepts under `<kb_root>/concepts/`.

## Procedure

1. **Use Cases (`<kb_root>/use-cases/uc-<nnn>-<slug>.md`):**
   - Set `type: Use Case`, `x-spec-id: UC-<NNN>` (3+ digits), `x-spec-operation-kind` (`command`, `scheduled-action`, or `query`), `x-spec-trigger` (`time` for `scheduled-action`, `actor` otherwise), and `x-spec-validation-mode` (`read-only` for `query`; `accumulate` or `short-circuit` otherwise). List context tag(s) before kind/topic tags in `tags`.
   - Include `# Goal`, `# Actors and context`, `# Trigger`, `# Required inputs`, `# Main success scenario`, `# Refusal outcomes` (in deterministic evaluation priority order), `# Rules applied`, and `# Requirements`.
2. **Reactions (`<kb_root>/reactions/<context>.md`):**
   - Set `type: Reaction Catalog` with `# Overview` and `# Reactions`.
   - Give each reaction a stable heading `## <CTX>-R<NNN> <Title>` documenting triggering event, required state, stage behavior matrix (covering every lifecycle stage including idempotent/terminal/escalation cases), emitted events, `# Rules applied`, and `# Requirements`.
3. **Events (`<kb_root>/events/<context>.md`):**
   - Set `type: Event Catalog` with `# Common envelope` and `# Events`.
   - Document each published domain event's business meaning, payload fields (linked to `Noun Concept` terms), producer operation, and subscribing contexts.
4. **Requirements (`<kb_root>/requirements/<context>.md` or `general.md`):**
   - Set `type: Requirement Set` with `# Requirements` table mapping each `FR-<CTX>-<NNN>` statement to every implementing operation (`UC-NNN` / `<CTX>-R<NNN>`) and governing rule (`BR-*`).
   - Verify reverse links: every operation cited by an `FR-*` must cite that `FR-*` under its own `# Requirements` section.
5. **Update stamps, indexes, and log:**
   - Refresh `generated.at` on every modified KB document.
   - Whenever refreshing `generated.at` on an existing KB document, remove every stale `verified:` entry (`verified.at <= generated.at`, i.e., drop the old `verified:` block) and reset `status: stable` to `status: draft` if no valid `human:` stamp remains; otherwise `okf check` fails and `okf stamp` refuses to re-stamp. Never manually fabricate `verified:` or set `status: stable`.
   - Keep `use-cases/index.md`, `reactions/index.md`, `events/index.md`, `requirements/index.md`, and `<kb_root>/log.md` synchronized.

## Verification Gate

```sh
cargo run --quiet --package specctl -- okf check
cargo run --quiet --package specctl -- profile check
```

## Handoff

Proceed to `sync-contracts` to project operations, refusals, events, and data
changes into `<contracts_root>/`.

---
name: define-context
description: "Phase-1 KB specialist (invoked via flow -> add-requirement or explicit /define-context): define a new autonomous bounded context or modify ownership boundaries between existing contexts across project.toml and <kb_root>/contexts/. Do not use as initial entry point for open requests before routing via flow."
---

# Define Context

Register a new bounded context or evolve boundaries between existing contexts.

## Entry Contract

- Phase-1 Knowledge Bundle specialist orchestrated by `add-requirement` after
  `flow` + `assess-impact` approval (unless explicitly invoked by name).
- If the user request is open-ended or spans contracts/code, route through
  `flow` first.

## Inputs to Read

- `project.toml` — `[contexts.*]` declarations (`code`, `display_name`, `has_http`, `publishes_events`, `schema`) and `[taxonomy]`.
- `<kit_root>/kb-profile/profile.toml` — `Bounded Context` required sections (`Purpose`, `Owned terms`).
- `<kb_root>/CONVENTIONS.md`, `<kb_root>/contexts/index.md`, and existing context documents under `<kb_root>/contexts/`.

## Procedure

1. **Declare context parameters in `project.toml`:**
   - Add or update `[contexts.<slug>]` with a unique uppercase 2–5 letter `code`, `display_name`, `has_http`, `publishes_events`, and database `schema`.
   - Add any new domain-specific terms/prefixes to `[purity]` so `specctl extract-check` protects `<kit_root>/` from leakage.
   - Add any new topic tags needed in `[taxonomy].topic_tags`.
2. **Author or update `<kb_root>/contexts/<slug>.md`:**
   - Set `type: Bounded Context`, canonical frontmatter, `status: draft`, and fresh `generated`.
   - Whenever editing an existing KB document (context, overview, or reassigned concept/rule) and refreshing `generated.at`, remove every stale `verified:` entry (`verified.at <= generated.at`, i.e., drop the old `verified:` block) and reset `status: stable` to `status: draft` if no valid `human:` stamp remains; otherwise `okf check` fails and `okf stamp` refuses to re-stamp. Never manually fabricate `verified:` or set `status: stable`.
   - Document `# Purpose`, `# Owned terms` (links to owned `Noun Concept` docs), `# Responsibilities`, `# Collaborations` (consumed/published events only — never shared state), and `# External counterparties` if applicable.
3. **Update companion KB files:**
   - Update `<kb_root>/contexts/index.md`, `<kb_root>/CONVENTIONS.md`, and `<kb_root>/overview/` architecture/journey summaries.
   - If reassigning ownership of existing concepts or rules, update `x-spec-owner-context`, tags, and cross-links atomically.
   - Record the boundary rationale with `record-decision` when introducing a new context or moving ownership.
   - Prepend an entry to `<kb_root>/log.md`.

## Verification Gate

```sh
cargo run --quiet --package specctl -- okf check
cargo run --quiet --package specctl -- profile check
cargo run --quiet --package specctl -- extract-check
```

## Handoff

Follow with `model-concept`, `write-rule`, `model-operation`, `sync-contracts`,
`design-domain`, and `implement-service` to populate the context's
specification, contracts, and Cargo crates.

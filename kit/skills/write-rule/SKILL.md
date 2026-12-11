---
name: write-rule
description: "Phase-1 KB specialist (invoked via flow -> add-requirement or explicit /write-rule): author or update an atomic Business Rule document in <kb_root>/rules/ with exhaustive boundary Examples tables and bidirectional operation traceability. Do not trigger directly on open feature or bug requests before routing via flow."
---

# Write Rule

Author or evolve an atomic `Business Rule` document under `<kb_root>/rules/`.

## Entry Contract

- Phase-1 Knowledge Bundle specialist orchestrated by `add-requirement` after
  `flow` + `assess-impact` approval (unless explicitly named by the user).
- If the request is an open feature change or bug report, route through `flow`
  first so downstream contracts, Rust domain tests, and `attest` bindings are
  never skipped.

## Inputs to Read

- `project.toml` — bounded context codes (`[contexts.*.code]`), `general_code`, and `topic_tags`.
- `<kit_root>/kb-profile/profile.toml` — allowed `rule_kinds`, `rule_scopes`, required sections, and frontmatter schema.
- `<kb_root>/CONVENTIONS.md` and `<kb_root>/rules/index.md` (to allocate the next 3-digit ID `BR-<CTX>-<NNN>`).
- Referenced concepts under `<kb_root>/concepts/` and operations under `<kb_root>/use-cases/` or `<kb_root>/reactions/`.

## Procedure

1. **Keep the rule atomic:** One testable domain statement per file. Split
   unrelated invariants into separate `BR-<CTX>-<NNN>` documents.
2. **Assign metadata:**
   - `x-spec-id: BR-<CTX>-<NNN>` (3-digit zero-padded sequence; use `general_code` only for cross-context general rules).
   - `x-spec-rule-kind`: `definitional` (calculation/classification) or `behavioral` (constraint/permission/prohibition).
   - `x-spec-rule-scope`: `derivation`, `classification`, `value`, `structure`, `transition`, `context-wide`, or `cross-context`.
   - Canonical frontmatter order with `status: draft`, context tag(s) listed before kind/topic tags in `tags`, and fresh `generated: { by: "...", at: "<RFC3339>" }`.
   - Whenever editing an existing rule document and refreshing `generated.at`, remove every stale `verified:` entry (`verified.at <= generated.at`, i.e., drop the old `verified:` block) and reset `status: stable` to `status: draft` if no valid `human:` stamp remains; otherwise `okf check` fails and `okf stamp` refuses to re-stamp. Never manually fabricate `verified:` or set `status: stable`.
3. **Write required sections in `<kb_root>/rules/br-<ctx>-<nnn>-<slug>.md`:**
   - `# Statement` — concise, unambiguous, declarative rule linking to owning `Noun Concept` terms.
   - `# Examples` — Markdown table with **concrete boundary rows** (minimum/maximum valid, just-outside invalid, exact boundary equality, edge cases, replay/conflict where relevant). Never use `TBD` or placeholders; every row becomes a deterministic attestation case `<RULE_ID>#<row>`.
   - `# Applies in` — relative links to every `Use Case` (`UC-NNN`) and/or `Reaction` (`<CTX>-R<NNN>`) enforcing this rule. Every rule must apply in at least one operation.
4. **Close bidirectional traceability:**
   - Ensure every operation cited under `# Applies in` also cites this rule under its `# Rules applied` section (via `model-operation` if updating operations together).
   - Update `<kb_root>/rules/index.md` in sorted ID order with matching description.
   - Prepend an entry in `<kb_root>/log.md`.

## Verification Gate

```sh
cargo run --quiet --package specctl -- okf check
cargo run --quiet --package specctl -- profile check
```

## Handoff

Invoke `model-operation` to wire `# Rules applied` and functional requirements,
then `sync-contracts`, `design-domain` / `implement-service`, and `attest` to
bind every `# Examples` row into the deterministic rule executor.

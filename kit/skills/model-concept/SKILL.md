---
name: model-concept
description: "Phase-1 KB specialist (invoked via flow -> add-requirement or explicit /model-concept): create or update a classified Noun Concept document in <kb_root>/concepts/ with x-spec-concept-kind, owning bounded context, structure, and stage property tables. Do not use as initial entry point for open requests before routing via flow."
---

# Model Concept

Author or evolve a `Noun Concept` document under `<kb_root>/concepts/`.

## Entry Contract

- Phase-1 Knowledge Bundle specialist orchestrated by `add-requirement` after
  `flow` + `assess-impact` approval (unless explicitly named by the user).
- Owns declarative domain nouns only; invariants belong to `write-rule`,
  operations/events to `model-operation`, and Rust ADTs to `design-domain`.

## Inputs to Read

- `project.toml` — valid context names (`[contexts.*]`), `shared_owner`, and `topic_tags`.
- `<kit_root>/kb-profile/profile.toml` — allowed `concept_kinds`, canonical frontmatter key order, required extensions, and required sections.
- `<kb_root>/CONVENTIONS.md` and `<kb_root>/concepts/index.md`.
- Target bounded context doc `<kb_root>/contexts/<context>.md` and related existing concept docs.

## Procedure

1. **Choose ownership and classification:**
   - Set `x-spec-owner-context` to a single bounded context from `project.toml` (or `shared` only for vocabulary genuinely shared across contexts).
   - Pick `x-spec-concept-kind` from `profile.toml`: `role`, `subject`, `part`, `category`, `composite`, `choice`, `measure`, `temporal`, or `identifier`.
2. **Author `<kb_root>/concepts/<slug>.md`:**
   - Follow exact canonical frontmatter key order: `type: Noun Concept`, `title`, `description`, `tags` (owner context + kind tag + topic tag), `status: draft`, `generated: { by: "...", at: "<RFC3339>" }`, `x-spec-concept-kind`, `x-spec-owner-context`.
   - Whenever editing an existing KB document and refreshing `generated.at`, remove every stale `verified:` entry (`verified.at <= generated.at`, i.e., drop the old `verified:` block) and reset `status: stable` to `status: draft` if no valid `human:` stamp remains; otherwise `okf check` fails and `okf stamp` refuses to re-stamp. Never manually fabricate `verified:` or set `status: stable`.
   - Write pure declarative business language (no implementation types, SQL, HTTP, or framework jargon).
   - Include required sections `# Definition` and `# Classification`.
   - For `composite` or `part`: document fields/components and governing value/structure rules.
   - For `choice` or `category`: enumerate every closed alternative clearly.
   - For lifecycle `subject`: include a `# Stage properties` section enumerating every stage, its carried attributes, and legal transitions.
   - Cross-link related concepts and rules with relative markdown links.
3. **Update bundle indexes and context ownership:**
   - Add or update the entry in `<kb_root>/concepts/index.md` (alphabetical, matching `description`).
   - Update `# Owned terms` in `<kb_root>/contexts/<context>.md` if introducing a new owned concept.
   - Update `<kb_root>/overview/concept-model.md` if the domain overview enumerates concepts.
   - Prepend a concise entry to `<kb_root>/log.md`.

## Verification Gate

```sh
cargo run --quiet --package specctl -- okf check
cargo run --quiet --package specctl -- profile check
```

## Handoff

Proceed to `write-rule` for constraints/derivations governing this concept, or
`design-domain` once KB and contract layers are complete.

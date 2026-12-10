# Knowledge Bundle Conventions

This bundle implements the reusable OKF v0.3 profile declared in `kit/kb-profile/profile.toml` with the project parameters declared in `project.toml`.

## Bounded Contexts

| Context | Code | Owns HTTP API | Publishes Events |
| :---- | :---- | :---- | :---- |
| Ordering | `ORD` | Yes | Yes |
| Billing | `BIL` | Yes | Yes |
| Shipping | `SHP` | Yes | Yes |
| Notifications | `NTF` | No | No |

Cross-cutting identifiers use code `GEN`, and shared concepts declare `x-spec-owner-context: shared`.

## Identifiers

- Business rules: `BR-<CTX>-<NNN>` or `BR-GEN-<NNN>`
- Use cases: `UC-<NNN>`
- Reactions: `<CTX>-R<NNN>`
- Functional requirements: `FR-<CTX>-<NNN>` or `FR-GEN-<NNN>`
- Architecture decisions: `ADR-<NNNN>`
- Attested computations: `AC-<KIND>-<ID>`

## Editorial Rules

- Keep business documents (`contexts/`, `concepts/`, `rules/`, `use-cases/`, `reactions/`, `events/`, `requirements/`) in pure domain language using declarative sentences; refer to bounded contexts by name (*Ordering*, *Billing*, *Shipping*, *Notifications*).
- Confine DMMF technical design vocabulary, persistence invariants, and implementation details to `design/`, `decisions/`, and the taxonomy mapping table.
- Include concrete boundary examples under `# Examples` in every `Business Rule`.
- Maintain bidirectional traceability: `# Rules applied` in use cases and reactions matches `# Applies in` in business rules, and functional requirements citing an operation appear under `# Requirements` of that operation.

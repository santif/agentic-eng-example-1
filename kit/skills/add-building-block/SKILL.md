---
name: add-building-block
description: "Toolkit extraction specialist (invoked via flow -> safe-refactor or add-requirement, or explicit /add-building-block): promote or author a reusable, project-agnostic library, CLI validator, profile rule, or skill inside <kit_root>/ (<kit_root>/rust/, <kit_root>/tools/, <kit_root>/kb-profile/, <kit_root>/skills/) with zero domain vocabulary and standalone extract-check verification. Not for project-specific refactoring inside <services_root>/ (use safe-refactor)."
---

# Add Building Block

Extract or add a project-agnostic technical library, tool check, or profile
capability inside `kit/`.

## Entry Contract

- Invoked via `flow` (`safe-refactor` or `add-requirement`) when two or more
  bounded contexts share a domain-neutral technical primitive or when extending
  `kit/tools/`, `kit/kb-profile/`, or `kit/skills/`.
- **Distinct from `safe-refactor`:** `safe-refactor` restructures project crates
  under `<services_root>/` or `<tests_root>/`; `add-building-block` governs
  assets inside `kit/` subject to `specctl extract-check`.

## Inputs to Read

- `AGENTS.md` and `project.toml` (specifically `[purity]` forbidden terms and ID prefixes).
- Existing crates and assets under `kit/rust/`, `kit/tools/`, `kit/kb-profile/`, and `kit/skills/`.
- `kit/tools/src/extract.rs` — exact rules enforced by `specctl extract-check`.

## Strict Extractability Rules

1. **Zero domain vocabulary:** Never mention any project name, bounded context
   name, business noun, domain fixture sample, or project-specific spec ID prefix
   anywhere inside `kit/` (including code, comments, tests, and docs).
2. **Self-contained manifests:** Every Rust crate in `kit/rust/` and
   `kit/tools/` MUST declare explicit package fields and dependency versions in
   its own `Cargo.toml` — NEVER use `.workspace = true` inheritance.
3. **Standalone compilation and tests:** Every crate in `kit/rust/` and
   `kit/tools/` must compile and pass its own unit/integration tests when
   copied out of this monorepo into an isolated workspace (`specctl extract-check`).
4. **No upward dependencies:** Nothing inside `kit/` may import or reference
   `kb/`, `contracts/`, `services/`, or `tests/`.

## Procedure

1. **Choose the right home in `kit/`:**
   - Rust runtime/infra library -> `kit/rust/<crate>/` (add self-contained `Cargo.toml`, `src/`, unit tests, and register in root workspace `Cargo.toml` members if used by services).
   - CLI validator or workflow gate -> `kit/tools/` (`specctl`) with synthetic domain-neutral tests in `kit/tools/tests/validation.rs`.
   - Reusable OKF profile extension -> `kit/kb-profile/profile.toml` + `README.md`.
   - Reusable agent runbook -> `<kit_root>/skills/<skill-name>/SKILL.md` with single-line double-quoted `description: "..."` (exposed via `.agents/skills`, `.claude/skills`, and `.cursor/skills`).
2. **Design clean, minimal public APIs:**
   - Prefer explicit inputs/traits over hidden globals.
   - Forbid `unsafe_code` and enforce `clippy::all` warnings-as-errors.
   - When adding a new I/O crate in `<kit_root>/rust/`, check `FORBIDDEN_*_DEPS` in `<kit_root>/tools/src/invariants.rs` (and update `<kb_root>/design/` via `record-decision` if layer permissions change).
3. **Wire consumers in the project** only after the standalone kit crate passes `extract-check`.

## Verification Gate

```sh
cargo run --quiet --package specctl -- extract-check
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
```

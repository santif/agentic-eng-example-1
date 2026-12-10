---
name: add-building-block
description: >-
  Promote a reusable, project-agnostic technical primitive or validator into
  kit/gleam/, kit/rust/, kit/tools/, kit/kb-profile/, or kit/skills/ while
  preserving standalone extractability and zero domain vocabulary. Use when
  two or more bounded contexts share a technical infrastructure pattern.
---

# Add Building Block

Extract or add a project-agnostic technical library, tool check, or profile
capability inside `kit/`.

## Inputs to Read

- `AGENTS.md` and `project.toml` (specifically `[purity]` forbidden terms and ID prefixes).
- Existing packages under `kit/gleam/`, `kit/rust/`, `kit/tools/`, `kit/kb-profile/`, and `kit/skills/`.
- `kit/tools/src/extract.rs` — exact rules enforced by `specctl extract-check`.

## Strict Extractability Rules

1. **Zero domain vocabulary:** Never mention any project name, bounded context
   name, business noun, domain fixture sample, or project-specific spec ID prefix
   anywhere inside `kit/` (including code, comments, tests, and docs).
2. **Self-contained manifests:** Every Rust crate in `kit/rust/` and
   `kit/tools/` MUST declare explicit package fields and dependency versions in
   its own `Cargo.toml` — NEVER use `.workspace = true` inheritance.
3. **Standalone compilation and tests:** Every crate in `kit/rust/` and package
   in `kit/gleam/` must compile and pass its own unit/integration tests when
   copied out of this monorepo into an isolated workspace (`specctl extract-check`).
4. **No upward dependencies:** Nothing inside `kit/` may import or reference
   `kb/`, `contracts/`, `design/`, `services/`, or `tests/`.

## Procedure

1. **Choose the right home in `kit/`:**
   - Pure Gleam helper -> `kit/gleam/<package>/` (add `gleam.toml`, `src/`, `test/`).
   - Rust runtime/infra library -> `kit/rust/<crate>/` (add self-contained `Cargo.toml`, `src/`, unit tests, and register in root workspace `Cargo.toml` members if used by services).
   - CLI validator or workflow gate -> `kit/tools/` (`specctl`) with synthetic domain-neutral tests in `kit/tools/tests/validation.rs`.
   - Reusable OKF profile extension -> `kit/kb-profile/profile.toml` + `README.md`.
   - Reusable agent runbook -> `kit/skills/<skill-name>/SKILL.md` (automatically exposed via `.agents/skills` and `.claude/skills`).
2. **Design clean, minimal public APIs:**
   - Prefer explicit inputs/traits over hidden globals.
   - Forbid `unsafe_code` and enforce `clippy::all` warnings-as-errors.
3. **Wire consumers in the project** only after the standalone kit package passes `extract-check`.

## Verification Gate

```sh
cargo run --quiet --package specctl -- extract-check
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
make gleam-check
```

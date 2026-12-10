# Agent Guide

Monorepo structured into:

- `kb/` — OKF v0.3 knowledge bundle (`kb/index.md` is the bundle root).
- `kit/` — Project-agnostic, extractable toolkit (`kb-profile`, `gleam`, `rust`, `tools`, `skills`). Must never reference project-specific vocabulary or anything outside `kit/`.
- `project.toml` — Project contexts, codes, topic tags, and purity guards.

## Commands

- `make check` — Rust formatting, clippy (`-D warnings`), tests, and `specctl check`.
- `make okf-check` — OKF v0.3 structural validation on `kb/`.
- `make profile-check` — Domain profile validation against `kit/kb-profile/profile.toml` and `project.toml`.
- `make extract-check` — Verifies `kit/` purity and standalone compilation outside this workspace.

## Rules

- Skills live in `kit/skills/` and are exposed through `.agents/skills` and `.claude/skills`.
- Every crate in `kit/rust/` and `kit/tools/` keeps a self-contained `Cargo.toml` (no `.workspace = true` inheritance).

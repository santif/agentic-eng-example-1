# Agent Guide

Monorepo structured into:

- `kb/` — OKF v0.3 knowledge bundle (`kb/index.md` is the bundle root).
- `contracts/` — Machine-readable HTTP OpenAPI, Event JSON Schema, refusal/edge, relational data, and golden-sample contracts.
- `services/` — Rust DMMF bounded-context crates (`domain`, `application`, `infra`, `presentation`) and service/BFF binaries.
- `web/` — Per-BFF React/TypeScript frontend portals governed by co-located Gherkin `.feature` specifications (when `web_root` is active in `project.toml`).
- `tests/` — Shared fixtures, deterministic Hurl E2E scenarios, container fault/ordering races, and stakeholder Gherkin acceptance features.
- `kit/` — Project-agnostic, extractable toolkit (`kb-profile`, `rust`, `typescript`, `tools`, `skills`). Must never reference project-specific vocabulary or anything outside `kit/`.
- `project.toml` — Project contexts, codes, topic tags, and purity guards.

## Commands

Requires Rust stable (`>= 1.90`, `rustfmt`, `clippy`), Node.js (`>= 22`), and `pnpm` (`10.34.10`, pinned via `packageManager` in `kit/typescript/package.json` and `web/package.json`).

- `make check` — Rust formatting, clippy (`-D warnings`), tests, frontend toolkit/portal checks (when present), and `specctl check`.
- `make okf-check` — OKF v0.3 structural validation on `kb/`.
- `make profile-check` — Domain profile validation against `kit/kb-profile/profile.toml` and `project.toml`.
- `make extract-check` — Verifies `kit/` purity, skill manifests, and standalone compilation outside this workspace.
- `make up` / `make down` — Build/start or tear down the local containerized stack.
- `make images` — Build all distroless production container images (`build-prod`, excluding dev features/binaries).
- `make test-e2e` / `make test-races` — Execute deterministic live Hurl scenarios and container-control race scripts.
- `make attest-all` — Run and verify all OKF §10 Attested Computations against a clean commit (`--strict-commit`).

## Rules

- Skills live in `kit/skills/` and are exposed through `.agents/skills`, `.claude/skills`, and `.cursor/skills`.
- **Front-door skill routing (`flow`):** For any non-trivial request (new feature, behavior change, deprecation/retirement, bugfix, refactor, blast-radius impact spike, drift or DoD check, acceptance run, human KB sign-off, PR creation, PR review, CI failure, or release) where the user did not explicitly name a specific skill, activate and follow the `flow` skill first. Do not jump directly into phase-specialist skills on open requests. Simple conceptual Q&A explanations and explicit single-command requests bypass `flow`.
- Every crate in `kit/rust/` and `kit/tools/` keeps a self-contained `Cargo.toml` (no `.workspace = true` inheritance), and every package in `kit/typescript/` keeps a self-contained `package.json` with zero dependencies outside `kit/`.

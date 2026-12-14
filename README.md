# The Shop — Agentic Software Factory Monorepo

Monorepo unifying formal domain specification (OKF v0.3), machine-readable interface and data contracts, Domain Modeling Made Functional (DMMF) and distributed production services in Rust, fast zero-container in-memory cross-context verification, and deterministic *Attested Computations*.

## Engineering onboarding

Start with the [engineering guide](docs/onboarding/README.md) to follow an order from checkout to settlement, trace a delivery fee through the code, and [run the project locally](docs/onboarding/README.md#local-development).

The accompanying Spanish presentation is available as a [PDF](docs/the-shop-ingenieria/The-Shop-ingenieria.pdf), an [editable PowerPoint](docs/the-shop-ingenieria/The-Shop-ingenieria.pptx), or an [offline HTML deck](docs/the-shop-ingenieria/The-Shop-ingenieria.html).

## Layout

- `kb/` — OKF v0.3 knowledge bundle (business contexts, concepts, rules, use cases, reactions, events, requirements, design guides, ADRs, and attested computations).
- `contracts/` — Normative OpenAPI specs, event JSON Schemas, refusal/edge catalogues, relational data invariants, and golden samples.
- `services/` — Bounded-context DMMF crates (`*-domain`, `*-application`, `*-infra`, `*-presentation`), fast in-memory multi-context verification, and distributed production binaries over PostgreSQL, NATS JetStream, Redis, and SMTP.
- `web/` — Per-BFF React/TypeScript frontend portals governed by co-located Gherkin `.feature` specifications (when `web_root` is active in `project.toml`).
- `tui/` — Standalone Rust workspace for the terminal UI, CLI, and gateway client.
- `tests/` — Shared canonical fixtures, Hurl E2E suites, deterministic fault/race suites, and Gherkin business acceptance specs.
- `kit/` — Project-agnostic, extractable toolkit (`kb-profile`, `rust`, `typescript`, `tools`, `skills`).

## Prerequisites

- Rust stable (`>= 1.90`, with `rustfmt` and `clippy`)
- Node.js (`>= 22`) and `pnpm` (`10.34.10`, pinned via `packageManager` in `kit/typescript/package.json` and `web/package.json`) for TypeScript toolkit and portal verification
- Docker with Compose v2 (for live-stack E2E, race suites, and `make attest-all`)

## Quick Start

```sh
make check
```

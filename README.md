# The Shop — Agentic Software Factory Monorepo

Monorepo unifying formal domain specification (OKF v0.3), machine-readable interface and data contracts, Domain Modeling Made Functional (DMMF) and distributed production services in Rust, fast zero-container in-memory cross-context verification, and deterministic *Attested Computations*.

## Layout

- `kb/` — OKF v0.3 knowledge bundle (business contexts, concepts, rules, use cases, reactions, events, requirements, design guides, ADRs, and attested computations).
- `contracts/` — Normative OpenAPI specs, event JSON Schemas, refusal/edge catalogues, relational data invariants, and golden samples.
- `services/` — Bounded-context DMMF crates (`*-domain`, `*-application`, `*-infra`, `*-presentation`), fast in-memory multi-context verification, and distributed production binaries over PostgreSQL, NATS JetStream, Redis, and SMTP.
- `tests/` — Shared canonical fixtures, Hurl E2E suites, deterministic fault/race suites, and Gherkin business acceptance specs.
- `kit/` — Project-agnostic, extractable toolkit (`kb-profile`, `rust`, `tools`, `skills`).

## Quick Start

```sh
make check
```

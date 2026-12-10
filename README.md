# The Shop — Agentic Software Factory Monorepo

Monorepo unifying formal domain specification (OKF v0.3), machine-readable interface and data contracts, executable functional design (Gleam + DMMF), production distributed services (Rust), and deterministic *Attested Computations*.

## Layout

- `kb/` — OKF v0.3 knowledge bundle (business contexts, concepts, rules, use cases, reactions, events, requirements, design guides, ADRs, and attested computations).
- `contracts/` — Normative OpenAPI specs, event JSON Schemas, refusal/edge catalogues, relational data invariants, and golden samples.
- `design/` — Pure in-memory executable functional reference in Gleam following *Domain Modeling Made Functional*.
- `services/` — Production distributed services in Rust over PostgreSQL, NATS JetStream, Redis, and SMTP.
- `tests/` — Shared canonical fixtures, Hurl E2E suites, deterministic fault/race suites, and Gherkin business acceptance specs.
- `kit/` — Project-agnostic, extractable toolkit (`kb-profile`, `gleam`, `rust`, `tools`, `skills`).

## Quick Start

```sh
make check
```

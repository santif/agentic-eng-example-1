---
name: sync-contracts
description: >-
  Synchronize machine-readable contracts under contracts/ (OpenAPI specs,
  event JSON Schemas, refusals.yaml, edge.yaml, relational data contracts, and
  golden samples) plus shared test fixtures with the knowledge bundle. Use
  after KB changes and before implementing design or service code.
---

# Sync Contracts

Project knowledge bundle specifications into normative machine-readable
contracts under `<contracts_root>/` and shared fixtures under `<tests_root>/fixtures/`.

## Inputs to Read

- `project.toml` — `contracts_root`, `tests_root`, bounded contexts (`has_http`, `publishes_events`, `schema`).
- Modified KB documents (`use-cases/`, `reactions/`, `events/`, `rules/`, `concepts/`, `design/data-model-standards.md`, `design/edge-and-adapters.md`).
- Existing files in `<contracts_root>/`:
  - `http/<context>.openapi.yaml`
  - `events/envelope.schema.json` and `events/<context>.<event>.schema.json`
  - `refusals.yaml`
  - `edge.yaml`
  - `data/<context>.yaml`
  - `samples/manifest.json` and `samples/**`

## Procedure

1. **Refusal catalogue (`contracts/refusals.yaml`):**
   - Register every new refusal code with exact HTTP status, description, and any `extra_fields` backed by `extra_field_schemas` (e.g., violation enums).
2. **HTTP OpenAPI specs (`contracts/http/<context>.openapi.yaml`):**
   - Keep `openapi: "3.1.0"`, strict `additionalProperties: false`, explicit `required` arrays, and whole-second UTC RFC 3339 date-time patterns (`^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$`).
   - Tag every operation with `x-spec-use-case: "UC-<NNN>"` and `x-spec-refusals: [...]` matching `refusals.yaml` and HTTP response codes.
   - Ensure every actor-triggered `Use Case` has an HTTP route (time-triggered scheduled actions need none).
3. **Edge security policy (`contracts/edge.yaml`):**
   - Add or update route entries (`context`, `method`, `path`, `role`, `use_case`) for every HTTP route so no endpoint is left unrouted or unauthenticated.
4. **Event JSON Schemas (`contracts/events/<context>.<event>.schema.json`):**
   - Conform strictly to `envelope.schema.json` required fields and UTC timestamp format.
   - Declare `x-spec-topic`, `x-spec-publisher`, `x-spec-consumers`, and `properties.event_type.const` matching the event slug.
5. **Relational data contracts (`contracts/data/<context>.yaml`):**
   - Keep `json_state_columns_allowed: false` (zero `json`/`jsonb` domain columns).
   - Declare typed columns, `primary_key`, `optimistic_version_column`, `unique_constraints`, stage `CHECK` invariants, and `request_fingerprints.commands` fields for idempotent commands.
6. **Golden samples and fixtures (`contracts/samples/`, `tests/fixtures/`):**
   - Add or update golden HTTP request/response, refusal, and event JSON samples and register every sample in `contracts/samples/manifest.json`.
   - Update shared inputs in `<tests_root>/fixtures/` if canonical reference payloads changed.

## Verification Gate

```sh
cargo run --quiet --package specctl -- contracts check
cargo run --quiet --package specctl -- trace
```

## Handoff

Proceed to `design-types` and `design-workflow` to implement the updated
contracts in the Gleam functional reference.

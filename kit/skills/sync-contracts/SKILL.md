---
name: sync-contracts
description: "Phase-2 contract specialist (invoked via flow -> add-requirement after KB gate, or via triage-ci / check-drift remediation, or explicit /sync-contracts): synchronize OpenAPI specs, external counterparty specs, event JSON Schemas, refusals.yaml, edge.yaml, relational data contracts, golden samples, and shared test fixtures with <kb_root>/. Do not use as initial entry point before KB specifications are settled."
---

# Sync Contracts

Project knowledge bundle specifications into normative machine-readable
contracts under `<contracts_root>/` and shared fixtures under `<tests_root>/fixtures/`.

## Entry Contract

- Phase-2 specialist invoked after `<kb_root>/` passes `okf check` and `profile
  check` (or during contract drift remediation), unless explicitly named by the
  user.
- Never alter contract rules here without matching truth in `<kb_root>/`; if the
  KB needs change, route through `flow` -> `add-requirement` Phase 1 first.

## Inputs to Read

- `project.toml` — `contracts_root`, `tests_root`, bounded contexts (`has_http`, `publishes_events`, `schema`).
- Modified KB documents (`use-cases/`, `reactions/`, `events/`, `rules/`, `concepts/`, `design/data-model-standards.md`, `design/edge-and-adapters.md`).
- Existing files in `<contracts_root>/`:
  - `http/<context>.openapi.yaml` and `external/*.openapi.yaml`
  - `events/envelope.schema.json` and `events/<context>.<event>.schema.json`
  - `refusals.yaml`
  - `edge.yaml`
  - `data/<context>.yaml`
  - `samples/manifest.json` and `samples/**`

## Procedure

1. **Refusal catalogue (`<contracts_root>/refusals.yaml`):**
   - Register every new refusal code with exact HTTP status, description, and any `extra_fields` backed by `extra_field_schemas` (e.g., violation enums).
2. **HTTP & external OpenAPI specs (`<contracts_root>/http/<context>.openapi.yaml`, `<contracts_root>/external/*.openapi.yaml`):**
   - Keep `openapi: "3.1.0"`, strict `additionalProperties: false`, explicit `required` arrays, and whole-second UTC RFC 3339 date-time patterns (`^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$`).
   - Tag every context HTTP operation with `x-spec-use-case: "UC-<NNN>"` and `x-spec-refusals: [...]` matching `refusals.yaml` and HTTP response codes; keep external counterparty OpenAPI contracts aligned with governing ADRs and design guides.
   - Ensure every actor-triggered `Use Case` has an HTTP route (time-triggered scheduled actions need none).
3. **Edge and BFF security policy (`<contracts_root>/edge.yaml`, plus `<contracts_root>/bff.yaml` when BFF portals are active):**
   - Add or update route entries (`context`, `method`, `path`, `role`, `use_case`) for every HTTP route so no endpoint is left unrouted or unauthenticated, and keep BFF portal route allowlists synchronized with `edge.yaml`.
4. **Event JSON Schemas (`<contracts_root>/events/<context>.<event>.schema.json`):**
   - Conform strictly to `envelope.schema.json` required fields and UTC timestamp format.
   - Declare `x-spec-topic`, `x-spec-publisher`, `x-spec-consumers`, and `properties.event_type.const` matching the event slug.
5. **Relational data contracts (`<contracts_root>/data/<context>.yaml`):**
   - Keep `json_state_columns_allowed: false` (zero `json`/`jsonb` domain columns).
   - Declare typed columns, `primary_key`, `optimistic_version_column`, `unique_constraints`, stage `CHECK` invariants, and `request_fingerprints.commands` fields for idempotent commands.
6. **Golden samples and fixtures (`<contracts_root>/samples/`, `<tests_root>/fixtures/`):**
   - Add or update golden HTTP request/response, refusal, external counterparty, and event JSON samples and register every sample in `<contracts_root>/samples/manifest.json`.
   - Update shared inputs in `<tests_root>/fixtures/` if canonical reference payloads changed.

## Verification Gate

```sh
cargo run --quiet --package specctl -- contracts check
```

## Handoff

Proceed to `design-domain` and `implement-service` to implement the updated
contracts in the Rust bounded-context crates.

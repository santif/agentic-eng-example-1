# Normative Interface and Data Contracts

Machine-readable source of truth shared by the Gleam executable reference (`design/`), production Rust services (`services/`), gateways, and verification suites (`tests/`). Governed by `kb/decisions/adr-0004-machine-readable-interface-contracts.md` and checked mechanically by `specctl contracts check`.

## Serialization Rules

1. **Timestamps:** Whole-second RFC 3339 UTC (`YYYY-MM-DDTHH:MM:SSZ`) on every HTTP body and event envelope (`ADR-0011`).
2. **Calendar dates:** ISO-8601 `YYYY-MM-DD` interpreted in Shop time (`Europe/London` by default).
3. **Money and quantities:** Whole integer units (`*_cents`, `grams`, `pieces`).
4. **Optional fields:** Absent optional values are omitted on JSON output (never serialized as `null`), except where a schema explicitly marks `nullable: true` (such as `upper_weight_limit_grams` on unit lines in `GET /shipping/picking-list`).
5. **Refusals:** Every HTTP refusal body carries `{"refusal": "<kebab-case-name>", ...}` as catalogued in `refusals.yaml`.
6. **Malformed input:** Both `design/` and `services/` return `400 {"refusal":"request-unreadable"}` on malformed JSON and `415` on non-JSON media types (`ADR-0005`).

## Contents

- `http/<context>.openapi.yaml` — Business HTTP APIs (`ordering`, `billing`, `shipping`).
- `external/payment-provider.openapi.yaml` — External payment provider HTTP protocol (`ADR-0007`).
- `edge.yaml` — Gateway JWT claims, role-to-route authorization matrix, header translation, and edge refusals (`ADR-0005`).
- `refusals.yaml` — Complete catalogue of refusal codes, HTTP statuses, and extra fields.
- `events/envelope.schema.json` + `events/<topic>.schema.json` — Common event envelope and all 17 event payload JSON Schemas.
- `data/<context>.yaml` — Normative relational data model invariants (zero `json`/`jsonb`, stage `CHECK`s, child tables, `UNIQUE`, canonical request fingerprint rules).
- `samples/` — Golden JSON payloads validated by `specctl`, Gleam, and Rust.

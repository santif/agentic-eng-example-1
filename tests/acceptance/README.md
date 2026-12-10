# Plain-Language Acceptance Suite

Stakeholder-readable Gherkin specifications under `features/` describing The Shop's behavior purely in business terms (zero wire field names, HTTP status codes, or internal architecture vocabulary).

## Separation from OKF §10 Attestation

Per [ADR-0010](../../kb/decisions/adr-0010-deterministic-attested-computations.md), this suite is executed by an AI operator or exploratory tester against the running local stack (`make up`) and is **strictly outside the deterministic OKF §10 attestation chain**.

- Deterministic verification and receipts live exclusively in `kb/computations/`, `services/bins/rule-executor`, `tests/e2e/`, and `tests/races/`, verified by `specctl attest verify`.
- Execution reports from exploratory or AI-assisted acceptance runs belong under `reports/` (gitignored except `.gitkeep`).

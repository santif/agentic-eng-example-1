# Plain-Language Cross-Actor Acceptance Suite

Stakeholder-readable Gherkin specifications under `features/` describing The Shop's end-to-end cross-actor business journeys purely in business and UX terms (zero DOM/CSS selectors, wire field names, HTTP status codes, headers, or framework/mock jargon).

## Separation from OKF §10 Attestation & Portal Slice Features

Per [ADR-0010](../../kb/decisions/adr-0010-deterministic-attested-computations.md), [ADR-0014](../../kb/decisions/adr-0014-multi-design-system-ui-kit-and-gherkin-frontends.md), and [ADR-0015](../../kb/decisions/adr-0015-agentic-portal-behavior-verification-and-evidence-model.md):

- **Distinct scope from `<web_root>/apps/<portal>/src/features/<slice>/<slice>.feature`:** Portal `.feature` files specify single-portal screen and flow behavior verified in `portal-browser` mode, whereas `tests/acceptance/features/*.feature` specify cross-context, multi-actor stakeholder journeys verified in `cross-actor-journey` mode (`specctl trace` rejects duplicate scenario titles sharing `# Design:` IDs across both suites).
- **Strictly outside OKF §10 deterministic attestation:** Deterministic verification and receipts live exclusively in `kb/computations/`, `services/bins/rule-executor`, `tests/e2e/`, and `tests/races/`, verified by `specctl attest verify`.
- **Evidence & reports:** Structured browser/journey verification evidence (`evidence.json`, `report.md`, PNG screenshots) is emitted under untracked `target/evidence/<run-id>/` and validated mechanically with `specctl evidence verify`, while narrative exploratory reports belong under `reports/` (gitignored).

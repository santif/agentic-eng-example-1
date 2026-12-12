# Plain-Language Cross-Actor Acceptance Suite

Stakeholder-readable Gherkin specifications under `features/` describing The Shop's end-to-end cross-actor business journeys purely in business and UX terms (zero DOM/CSS selectors, wire field names, HTTP status codes, headers, or framework/mock jargon).

## Separation from OKF §10 Attestation & Portal Slice Features

Per [ADR-0010](../../kb/decisions/adr-0010-deterministic-attested-computations.md), [ADR-0014](../../kb/decisions/adr-0014-multi-design-system-ui-kit-and-gherkin-frontends.md), and [ADR-0015](../../kb/decisions/adr-0015-agentic-portal-behavior-verification-and-evidence-model.md):

- **Distinct scope from `<web_root>/apps/<portal>/src/features/<slice>/<slice>.feature`:** Portal `.feature` files specify single-portal screen and flow behavior verified in `portal-browser` mode via `@kit/testing/browser` (`target/evidence/<run-id>/`, validated with `specctl evidence verify --check-tree`), whereas `tests/acceptance/features/*.feature` specify cross-context, multi-actor stakeholder journeys executed in `cross-actor-journey` mode (`specctl trace` rejects duplicate scenario titles sharing `# Design:` IDs across both suites).
- **Exploratory / multi-gateway execution when `When` requires external-world events:** Because cross-actor journeys trigger external clock transitions, payment-provider settlements, and multi-role handoffs inside `When` steps, `cross-actor-journey` runs primarily as an exploratory gateway/control-plane suite emitting timestamped Markdown reports under `reports/` (gitignored except `.gitkeep`), while browser receipts under `target/evidence/<run-id>/` apply to browser-driven slices obeying `Given`-only setup capabilities.
- **Strictly outside OKF §10 deterministic attestation:** Deterministic verification and receipts live exclusively in `kb/computations/`, `services/bins/rule-executor`, `tests/e2e/`, and `tests/races/`, verified by `specctl attest verify`.

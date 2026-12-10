---
type: Attested Computation
title: "AC-SCENARIO-UNFULFILLABLE-FAILURE Unfulfillable picking and delivery failures"
description: "Deterministic Hurl scenario verifying all-zero unfulfillable picking cancellation and delivery failures with and without automatic delivery refunds."
tags: [ordering, billing, shipping, notifications, computation, attestation]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T17:30:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: AC-SCENARIO-UNFULFILLABLE-FAILURE
x-spec-computation-kind: scenario
---

# Specification

Attests unfulfillable shipment and failed delivery flows across:

- [UC-006](../use-cases/uc-006-pick-a-shipment.md), [UC-007](../use-cases/uc-007-dispatch-a-shipment.md), [UC-008](../use-cases/uc-008-report-a-delivery-outcome.md), [UC-010](../use-cases/uc-010-track-an-order.md)
- [BR-SHP-007](../rules/br-shp-007-unfulfillable-shipment.md), [BR-ORD-019](../rules/br-ord-019-automatic-cancellation.md), [BR-ORD-020](../rules/br-ord-020-refund-on-failed-delivery.md), [BR-BIL-006](../rules/br-bil-006-payment-of-a-cancelled-order.md), [BR-BIL-007](../rules/br-bil-007-refund-limit.md)

# Parameters

- Suite file: `tests/e2e/03-unfulfillable-and-delivery-failure.hurl`
- Clock control: frozen via `ops` (`PUT /clock`)

# Runtime

- Runtime artifact: `tests/e2e/run.sh`
- Runtime artifact: `tests/e2e/03-unfulfillable-and-delivery-failure.hurl`
- Runtime artifact: `compose.yaml`
- Runtime images: `compose`

```sh
./tests/e2e/run.sh tests/e2e/03-unfulfillable-and-delivery-failure.hurl
```

# Verification

- Exit code: `0`
- Expect stdout contains: `E2E_OK: tests/e2e/03-unfulfillable-and-delivery-failure.hurl`

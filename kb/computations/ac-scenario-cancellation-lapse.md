---
type: Attested Computation
title: "AC-SCENARIO-CANCELLATION-LAPSE Cancellation and unpaid lapse"
description: "Deterministic Hurl scenario verifying pre-cut-off customer cancellation with voiding/notice suppression and post-cut-off automated payment lapse."
tags: [ordering, billing, shipping, notifications, computation, attestation]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T17:30:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: AC-SCENARIO-CANCELLATION-LAPSE
x-spec-computation-kind: scenario
---

# Specification

Attests cancellation and payment lapse flows across:

- [UC-003](../use-cases/uc-003-cancel-an-order.md), [UC-004](../use-cases/uc-004-lapse-an-unpaid-payment.md), [UC-010](../use-cases/uc-010-track-an-order.md)
- [BR-ORD-018](../rules/br-ord-018-customer-cancellation.md), [BR-ORD-019](../rules/br-ord-019-automatic-cancellation.md), [BR-BIL-003](../rules/br-bil-003-lapse-of-unpaid-payments.md), [BR-BIL-006](../rules/br-bil-006-payment-of-a-cancelled-order.md), [BR-SHP-012](../rules/br-shp-012-shipment-of-a-cancelled-order.md), [BR-NTF-002](../rules/br-ntf-002-cancelled-order-notice-suppression.md)

# Parameters

- Suite file: `tests/e2e/02-cancellation-and-lapse.hurl`
- Clock control: frozen via `ops` (`PUT /clock`)

# Runtime

- Runtime artifact: `tests/e2e/run.sh`
- Runtime artifact: `tests/e2e/02-cancellation-and-lapse.hurl`
- Runtime artifact: `compose.yaml`
- Runtime images: `compose`

```sh
./tests/e2e/run.sh tests/e2e/02-cancellation-and-lapse.hurl
```

# Verification

- Exit code: `0`
- Expect stdout contains: `E2E_OK: tests/e2e/02-cancellation-and-lapse.hurl`

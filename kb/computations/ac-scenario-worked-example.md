---
type: Attested Computation
title: "AC-SCENARIO-WORKED-EXAMPLE Worked example order journey"
description: "Deterministic end-to-end Hurl scenario verifying the complete worked-example order journey across gateways, workers, provider simulator, and Mailpit."
tags: [ordering, billing, shipping, notifications, computation, attestation]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T17:30:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: AC-SCENARIO-WORKED-EXAMPLE
x-spec-computation-kind: scenario
---

# Specification

Attests the end-to-end [worked example](../overview/worked-example.md) across:

- [UC-001](../use-cases/uc-001-place-an-order.md), [UC-002](../use-cases/uc-002-pay-for-an-order.md), [UC-005](../use-cases/uc-005-view-the-picking-list.md), [UC-006](../use-cases/uc-006-pick-a-shipment.md), [UC-007](../use-cases/uc-007-dispatch-a-shipment.md), [UC-008](../use-cases/uc-008-report-a-delivery-outcome.md), [UC-009](../use-cases/uc-009-request-a-line-refund.md), [UC-010](../use-cases/uc-010-track-an-order.md), [UC-011](../use-cases/uc-011-add-a-product.md)
- [BR-ORD-012](../rules/br-ord-012-line-amounts.md), [BR-ORD-015](../rules/br-ord-015-maximum-total.md), [BR-ORD-016](../rules/br-ord-016-final-total.md), [BR-BIL-004](../rules/br-bil-004-captured-amount.md), [BR-BIL-007](../rules/br-bil-007-refund-limit.md), [BR-NTF-003](../rules/br-ntf-003-window-wording-against-cut-off.md)

# Parameters

- Suite file: `tests/e2e/01-worked-example-happy-path.hurl`
- Clock control: frozen via `ops` (`PUT /clock`)

# Runtime

- Runtime artifact: `tests/e2e/run.sh`
- Runtime artifact: `tests/e2e/01-worked-example-happy-path.hurl`
- Runtime artifact: `compose.yaml`
- Runtime images: `compose`

```sh
./tests/e2e/run.sh tests/e2e/01-worked-example-happy-path.hurl
```

# Verification

- Exit code: `0`
- Expect stdout contains: `E2E_OK: tests/e2e/01-worked-example-happy-path.hurl`

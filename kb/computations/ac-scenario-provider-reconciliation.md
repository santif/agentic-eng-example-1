---
type: Attested Computation
title: "AC-SCENARIO-PROVIDER-RECONCILIATION Payment provider timeout reconciliation"
description: "Deterministic Hurl scenario scripting provider 503 unavailability and verifying scheduler inquiry reconciliation without duplicate charges."
tags: [billing, ordering, computation, attestation, payment]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T17:30:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: AC-SCENARIO-PROVIDER-RECONCILIATION
x-spec-computation-kind: scenario
---

# Specification

Attests payment provider failure and scheduler reconciliation semantics across:

- [ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)
- [BR-BIL-002](../rules/br-bil-002-payment-attempt-window.md), [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)
- [UC-002](../use-cases/uc-002-pay-for-an-order.md), [UC-004](../use-cases/uc-004-lapse-an-unpaid-payment.md)

# Parameters

- Suite file: `tests/e2e/05-provider-timeout-reconciliation.hurl`

# Runtime

- Runtime artifact: `tests/e2e/run.sh`
- Runtime artifact: `tests/e2e/05-provider-timeout-reconciliation.hurl`
- Runtime artifact: `compose.yaml`
- Runtime images: `compose`

```sh
./tests/e2e/run.sh tests/e2e/05-provider-timeout-reconciliation.hurl
```

# Verification

- Exit code: `0`
- Expect stdout contains: `E2E_OK: tests/e2e/05-provider-timeout-reconciliation.hurl`

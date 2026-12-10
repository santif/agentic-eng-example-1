---
type: Attested Computation
title: "AC-RACE-CANCEL-VS-LAPSE Cancel vs payment lapse and post-cut-off authorization"
description: "Deterministic container-control race verifying cancel vs lapse convergence in both orders and confirming post-cut-off authorization without pending cancellation."
tags: [ordering, billing, computation, attestation, lifecycle, payment]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T17:30:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: AC-RACE-CANCEL-VS-LAPSE
x-spec-computation-kind: race
---

# Specification

Attests cancel-vs-lapse convergence and post-cut-off authorization handling:

- [ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)
- [General requirements](../requirements/general.md) (`FR-GEN-009`)
- [BR-BIL-003](../rules/br-bil-003-lapse-of-unpaid-payments.md), [BR-BIL-006](../rules/br-bil-006-payment-of-a-cancelled-order.md), [BR-ORD-018](../rules/br-ord-018-customer-cancellation.md), [BR-ORD-019](../rules/br-ord-019-automatic-cancellation.md)
- [UC-004](../use-cases/uc-004-lapse-an-unpaid-payment.md)

# Parameters

- Race script: `tests/races/07-cancel-vs-lapse-and-post-cutoff-auth.sh`
- Fault injection: `docker compose pause billing-worker` across cut-off boundary plus pending attempt settling post-cut-off

# Runtime

- Runtime artifact: `tests/races/run.sh`
- Runtime artifact: `tests/races/07-cancel-vs-lapse-and-post-cutoff-auth.sh`
- Runtime artifact: `compose.yaml`
- Runtime images: `compose`

```sh
./tests/races/run.sh tests/races/07-cancel-vs-lapse-and-post-cutoff-auth.sh
```

# Verification

- Exit code: `0`
- Expect stdout contains: `RACE_OK: 07-cancel-vs-lapse-and-post-cutoff-auth`

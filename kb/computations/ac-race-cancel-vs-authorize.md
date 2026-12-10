---
type: Attested Computation
title: "AC-RACE-CANCEL-VS-AUTHORIZE Cancellation vs authorization race"
description: "Deterministic container-control race verifying cross-context convergence when customer cancellation and payment authorization overlap across paused workers."
tags: [ordering, billing, computation, attestation, lifecycle, payment]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T17:30:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: AC-RACE-CANCEL-VS-AUTHORIZE
x-spec-computation-kind: race
---

# Specification

Attests cross-context convergence under concurrent cancellation and authorization:

- [General requirements](../requirements/general.md) (`FR-GEN-009`)
- [BR-BIL-006](../rules/br-bil-006-payment-of-a-cancelled-order.md), [BR-ORD-017](../rules/br-ord-017-confirmation.md)
- [Billing reactions](../reactions/billing.md), [Ordering reactions](../reactions/ordering.md)

# Parameters

- Race script: `tests/races/01-cancel-vs-authorize-race.sh`
- Fault injection: `docker compose pause ordering-worker billing-worker`

# Runtime

- Runtime artifact: `tests/races/run.sh`
- Runtime artifact: `tests/races/01-cancel-vs-authorize-race.sh`
- Runtime artifact: `compose.yaml`
- Runtime images: `compose`

```sh
./tests/races/run.sh tests/races/01-cancel-vs-authorize-race.sh
```

# Verification

- Exit code: `0`
- Expect stdout contains: `RACE_OK: 01-cancel-vs-authorize-race`

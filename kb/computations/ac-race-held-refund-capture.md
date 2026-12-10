---
type: Attested Computation
title: "AC-RACE-HELD-REFUND-CAPTURE Held refund during capture latency"
description: "Deterministic container-control race verifying a Refund Granted arriving while capture is pending is held and automatically paid out once capture settles."
tags: [billing, ordering, shipping, computation, attestation, payment, refund]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T17:30:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: AC-RACE-HELD-REFUND-CAPTURE
x-spec-computation-kind: race
---

# Specification

Attests held-refund payout convergence across capture settlement latency:

- [ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)
- [General requirements](../requirements/general.md) (`FR-GEN-009`)
- [BR-BIL-007](../rules/br-bil-007-refund-limit.md), [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)
- [Billing reactions](../reactions/billing.md) (`BIL-R003`, `BIL-R004`)

# Parameters

- Race script: `tests/races/05-held-refund-during-capture-latency.sh`
- Fault injection: scripted `pending` capture held across delivery failure until settled

# Runtime

- Runtime artifact: `tests/races/run.sh`
- Runtime artifact: `tests/races/05-held-refund-during-capture-latency.sh`
- Runtime artifact: `compose.yaml`
- Runtime images: `compose`

```sh
./tests/races/run.sh tests/races/05-held-refund-during-capture-latency.sh
```

# Verification

- Exit code: `0`
- Expect stdout contains: `RACE_OK: 05-held-refund-during-capture-latency`

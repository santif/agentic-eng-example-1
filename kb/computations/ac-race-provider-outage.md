---
type: Attested Computation
title: "AC-RACE-PROVIDER-OUTAGE Payment provider outage during capture"
description: "Deterministic container-control race pausing payment-provider-sim during capture and verifying scheduler recovery to a single capture."
tags: [billing, ordering, shipping, computation, attestation, payment]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T17:30:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: AC-RACE-PROVIDER-OUTAGE
x-spec-computation-kind: race
---

# Specification

Attests capture settlement convergence across live payment provider outage and recovery:

- [ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)
- [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)
- [Billing reactions](../reactions/billing.md) (`BIL-R003`)

# Parameters

- Race script: `tests/races/03-provider-outage-and-recovery.sh`
- Fault injection: `docker compose stop payment-provider-sim && docker compose start payment-provider-sim`

# Runtime

- Runtime artifact: `tests/races/run.sh`
- Runtime artifact: `tests/races/03-provider-outage-and-recovery.sh`
- Runtime artifact: `compose.yaml`
- Runtime images: `compose`

```sh
./tests/races/run.sh tests/races/03-provider-outage-and-recovery.sh
```

# Verification

- Exit code: `0`
- Expect stdout contains: `RACE_OK: 03-provider-outage-and-recovery`

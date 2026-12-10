---
type: Attested Computation
title: "AC-RACE-WORKER-CRASH-REDELIVERY Worker crash and JetStream redelivery"
description: "Deterministic container-control race verifying zero lost events and single shipment creation when shipping-worker is killed mid-flight and restarted."
tags: [ordering, shipping, computation, attestation, architecture]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T17:30:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: AC-RACE-WORKER-CRASH-REDELIVERY
x-spec-computation-kind: race
---

# Specification

Attests JetStream durable delivery and idempotent reaction handling across worker crashes:

- [ADR-0006](../decisions/adr-0006-single-stream-ordered-event-delivery.md)
- [General requirements](../requirements/general.md) (`FR-GEN-008`, `FR-GEN-009`)
- [Shipping reactions](../reactions/shipping.md) (`SHP-R001`)

# Parameters

- Race script: `tests/races/02-worker-crash-redelivery.sh`
- Fault injection: `docker compose pause postgres`, pull delivered unacked message (`num_ack_pending=1`), `docker compose kill shipping-worker`, unpause Postgres, restart worker

# Runtime

- Runtime artifact: `tests/races/run.sh`
- Runtime artifact: `tests/races/02-worker-crash-redelivery.sh`
- Runtime artifact: `compose.yaml`
- Runtime images: `compose`

```sh
./tests/races/run.sh tests/races/02-worker-crash-redelivery.sh
```

# Verification

- Exit code: `0`
- Expect stdout contains: `RACE_OK: 02-worker-crash-redelivery`

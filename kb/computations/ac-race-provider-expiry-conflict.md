---
type: Attested Computation
title: "AC-RACE-PROVIDER-EXPIRY-CONFLICT Provider 404 expiry, 409 conflict, and capture-failed"
description: "Deterministic container-control race verifying ADR-0007 404 expiry closure without waiting for cut-off, 409 conflict reconciliation, and capture-failed preservation of UC-010 status."
tags: [billing, ordering, shipping, computation, attestation, payment]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T17:30:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: AC-RACE-PROVIDER-EXPIRY-CONFLICT
x-spec-computation-kind: race
---

# Specification

Attests ADR-0007 provider expiry, conflict reconciliation, and capture-failed escalation handling:

- [ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)
- [BR-BIL-002](../rules/br-bil-002-payment-attempt-window.md), [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)
- [Billing reactions](../reactions/billing.md) (`BIL-R003`, `BIL-R004`), [UC-010](../use-cases/uc-010-track-an-order.md)

# Parameters

- Race script: `tests/races/04-adr0007-404-expiry-and-conflict-capture-failed.sh`
- Fault injection: `docker compose pause billing-scheduler` + scripted `drop-put`, `conflict`, and permanent `declined` provider outcomes

# Runtime

- Runtime artifact: `tests/races/run.sh`
- Runtime artifact: `tests/races/04-adr0007-404-expiry-and-conflict-capture-failed.sh`
- Runtime artifact: `compose.yaml`
- Runtime images: `compose`

```sh
./tests/races/run.sh tests/races/04-adr0007-404-expiry-and-conflict-capture-failed.sh
```

# Verification

- Exit code: `0`
- Expect stdout contains: `RACE_OK: 04-adr0007-404-expiry-and-conflict-capture-failed`

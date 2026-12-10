---
type: Attested Computation
title: "AC-RACE-NOTIFICATIONS-ORDERING-DLQ Out-of-order, duplicate, and dead-letter notifications"
description: "Deterministic live-bus race verifying out-of-order waiting news buffering, duplicate event deduplication, and malformed poison dead-lettering in Notifications."
tags: [notifications, ordering, billing, computation, attestation, notification]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T17:30:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: AC-RACE-NOTIFICATIONS-ORDERING-DLQ
x-spec-computation-kind: race
---

# Specification

Attests out-of-order waiting news buffering, duplicate suppression, and dead-letter isolation:

- [ADR-0006](../decisions/adr-0006-single-stream-ordered-event-delivery.md)
- [General requirements](../requirements/general.md) (`FR-GEN-008`)
- [BR-NTF-001](../rules/br-ntf-001-known-recipient-required.md)
- [Notifications reactions](../reactions/notifications.md) (`NTF-R001`, `NTF-R002`)

# Parameters

- Race script: `tests/races/06-notifications-out-of-order-duplicate-and-dead-letter.sh`
- Fault injection: out-of-order `billing.payment-declined`, duplicate delivery, and malformed poison payload via `ops`

# Runtime

- Runtime artifact: `tests/races/run.sh`
- Runtime artifact: `tests/races/06-notifications-out-of-order-duplicate-and-dead-letter.sh`
- Runtime artifact: `compose.yaml`
- Runtime images: `compose`

```sh
./tests/races/run.sh tests/races/06-notifications-out-of-order-duplicate-and-dead-letter.sh
```

# Verification

- Exit code: `0`
- Expect stdout contains: `RACE_OK: 06-notifications-out-of-order-duplicate-and-dead-letter`

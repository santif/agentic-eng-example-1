---
type: Attested Computation
title: "AC-SCENARIO-EDGE-IDEMPOTENCE Edge security, idempotence, and catalogue"
description: "Deterministic Hurl scenario verifying gateway JWT/role enforcement, header sanitization, Idempotency-Key replay/conflict, malformed input refusals, and catalogue updates."
tags: [ordering, billing, shipping, computation, attestation, edge, idempotence]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T17:30:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: AC-SCENARIO-EDGE-IDEMPOTENCE
x-spec-computation-kind: scenario
---

# Specification

Attests edge security, idempotence, ownership, and catalogue operations across:

- [ADR-0003](../decisions/adr-0003-canonical-request-fingerprint.md), [ADR-0005](../decisions/adr-0005-gateway-edge-authentication.md)
- [BR-GEN-001](../rules/br-gen-001-repeated-requests.md), [BR-GEN-002](../rules/br-gen-002-own-orders-only.md)
- [UC-001](../use-cases/uc-001-place-an-order.md), [UC-002](../use-cases/uc-002-pay-for-an-order.md), [UC-010](../use-cases/uc-010-track-an-order.md), [UC-012](../use-cases/uc-012-set-a-product-price.md), [UC-013](../use-cases/uc-013-change-product-offer-status.md)

# Parameters

- Suite file: `tests/e2e/04-edge-security-idempotence-and-refusals.hurl`

# Runtime

- Runtime artifact: `tests/e2e/run.sh`
- Runtime artifact: `tests/e2e/04-edge-security-idempotence-and-refusals.hurl`
- Runtime artifact: `compose.yaml`
- Runtime images: `compose`

```sh
./tests/e2e/run.sh tests/e2e/04-edge-security-idempotence-and-refusals.hurl
```

# Verification

- Exit code: `0`
- Expect stdout contains: `E2E_OK: tests/e2e/04-edge-security-idempotence-and-refusals.hurl`

---
type: Attested Computation
title: "AC-SCENARIO-DELIVERY-NOTE Optional delivery note end-to-end journey"
description: "Deterministic Hurl scenario verifying optional delivery note validation (BR-ORD-027), null-equals-omitted idempotence (BR-GEN-001), Unicode code-point and NBSP persistence across PostgreSQL, Order Confirmed propagation to Shipping, and picking list display (UC-005)."
tags: [ordering, billing, shipping, notifications, computation, attestation]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T22:10:00Z" }
x-spec-id: AC-SCENARIO-DELIVERY-NOTE
x-spec-computation-kind: scenario
---

# Specification

Attests optional `delivery note` handling across Ordering, Shipping, and backwards-compatible consumers:

- [UC-001](../use-cases/uc-001-place-an-order.md), [UC-002](../use-cases/uc-002-pay-for-an-order.md), [UC-005](../use-cases/uc-005-view-the-picking-list.md), [UC-010](../use-cases/uc-010-track-an-order.md), [UC-011](../use-cases/uc-011-add-a-product.md)
- [SHP-R001](../reactions/shipping.md#shp-r001-create-shipment)
- [BR-ORD-027](../rules/br-ord-027-delivery-note-form.md), [BR-GEN-001](../rules/br-gen-001-repeated-requests.md)

# Parameters

- Suite file: `tests/e2e/06-delivery-note.hurl`
- Clock control: frozen via `ops` (`PUT /clock`)

# Runtime

- Runtime artifact: `tests/e2e/run.sh`
- Runtime artifact: `tests/e2e/06-delivery-note.hurl`
- Runtime artifact: `compose.yaml`
- Runtime images: `compose`

```sh
./tests/e2e/run.sh tests/e2e/06-delivery-note.hurl
```

# Verification

- Exit code: `0`
- Expect stdout contains: `E2E_OK: tests/e2e/06-delivery-note.hurl`

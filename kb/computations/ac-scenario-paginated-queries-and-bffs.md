---
type: Attested Computation
title: "AC-SCENARIO-PAGINATED-QUERIES-AND-BFFS Paginated read queries and declarative BFF gateways"
description: "Deterministic Hurl scenario verifying paginated read queries (UC-014..017, BR-GEN-002..004, BR-ORD-028..030, BR-SHP-016..017) and declarative Redis-session/CSRF BFF gateways (ADR-0013) coexisting with context edge gateways."
tags: [ordering, billing, shipping, notifications, edge, computation, attestation]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T10:35:00Z" }
x-spec-id: AC-SCENARIO-PAGINATED-QUERIES-AND-BFFS
x-spec-computation-kind: scenario
---

# Specification

Attests the four paginated read-query use cases and the four declarative Rust Backend-for-Frontend gateways across Ordering, Billing, and Shipping:

- [ADR-0013](../decisions/adr-0013-declarative-rust-bff-gateways.md)
- [UC-014](../use-cases/uc-014-browse-the-offered-catalogue.md), [UC-015](../use-cases/uc-015-list-catalogue-products.md), [UC-016](../use-cases/uc-016-list-customer-orders.md), [UC-017](../use-cases/uc-017-list-carrier-shipments.md)
- [BR-GEN-002](../rules/br-gen-002-own-orders-only.md), [BR-GEN-003](../rules/br-gen-003-list-page-size-bounds.md), [BR-GEN-004](../rules/br-gen-004-list-cursor-continuation.md)
- [BR-ORD-028](../rules/br-ord-028-customer-catalogue-offer-visibility.md), [BR-ORD-029](../rules/br-ord-029-catalogue-query-filtering-and-sort-order.md), [BR-ORD-030](../rules/br-ord-030-customer-order-list-filtering-and-sort-order.md)
- [BR-SHP-016](../rules/br-shp-016-carrier-shipment-list-visibility.md), [BR-SHP-017](../rules/br-shp-017-carrier-shipment-list-filtering-and-sort-order.md)

# Parameters

- Suite file: `tests/e2e/07-paginated-queries-and-bffs.hurl`
- Clock control: frozen via `ops` (`PUT /clock`)

# Runtime

- Runtime artifact: `tests/e2e/run.sh`
- Runtime artifact: `tests/e2e/07-paginated-queries-and-bffs.hurl`
- Runtime artifact: `contracts/bff.yaml`
- Runtime artifact: `contracts/edge.yaml`
- Runtime artifact: `compose.yaml`
- Runtime images: `compose`

```sh
./tests/e2e/run.sh tests/e2e/07-paginated-queries-and-bffs.hurl
```

# Verification

- Exit code: `0`
- Expect stdout contains: `E2E_OK: tests/e2e/07-paginated-queries-and-bffs.hurl`

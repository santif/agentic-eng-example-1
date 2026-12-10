---
type: Noun Concept
title: "product code"
description: "A product code is the permanent unique identifier of a product."
tags: [ordering, shipping, identifier, catalogue]
status: draft
generated: { by: "claude-code/claude-opus-5-5", at: "2026-12-10T23:02:01Z" }
x-spec-concept-kind: identifier
x-spec-owner-context: ordering
---

# Definition

The unique code assigned by a [merchandiser](merchandiser.md) to identify one [product](product.md) across the catalogue, order lines, shipment lines, picking results, and line refunds.

# Classification

- Concept kind: `identifier`
- Owner context: [Ordering](../contexts/ordering.md) (communicated to [Shipping](../contexts/shipping.md) via [Order Confirmed](../events/ordering.md#order-confirmed))

# Structure

- Sequence of characters holding at least one visible character, assigned when adding a product ([UC-011](../use-cases/uc-011-add-a-product.md)).
- Globally unique across all catalogue products and permanently bound to its product upon addition ([BR-ORD-023](../rules/br-ord-023-product-code-and-name.md), [BR-ORD-025](../rules/br-ord-025-product-code-catalogue-registry.md)).
- Identifies an [order line](order-line.md) within an order ([BR-ORD-003](../rules/br-ord-003-one-line-per-product.md)) and a [shipment line](shipment-line.md) within a shipment.

# Examples

`PEAR-CONF`, `APPL-GALA`, `OIL-OLIV-1L`

# Governing rules

[BR-ORD-003](../rules/br-ord-003-one-line-per-product.md) · [BR-ORD-023](../rules/br-ord-023-product-code-and-name.md) · [BR-ORD-025](../rules/br-ord-025-product-code-catalogue-registry.md) · [BR-SHP-006](../rules/br-shp-006-complete-picking-result.md)

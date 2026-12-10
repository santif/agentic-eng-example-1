---
type: Noun Concept
title: "weight tolerance"
description: "A weight tolerance is the additional weight above requested weight permitted when picking a weighed product."
tags: [shipping, ordering, measure, picking, pricing]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: measure
x-spec-owner-context: shared
---

# Definition

The positive [weight](quantity.md#weight) margin by which the [picked quantity](shipment-line.md#picked-quantity) of a [weighed product](weighed-product.md) may exceed its [requested quantity](order-line.md#requested-quantity).

# Classification

- Concept kind: `measure`
- Owner context: `shared` (applied by Ordering for maximum total calculation and by Shipping for picking validation)

# Structure

- Derived deterministically as 10% of the line's requested weight ([BR-SHP-003](../rules/br-shp-003-weight-tolerance.md)).
- Because every requested weight is a multiple of `50 g` ([BR-ORD-005](../rules/br-ord-005-requested-weight.md)), every weight tolerance is an exact multiple of `5 g` (from `5 g` to `1,000 g`).
- Bounds upward deviation only; lower picked weights extend down to `0 g`.

# Governing rules

[BR-SHP-003](../rules/br-shp-003-weight-tolerance.md) · [BR-SHP-004](../rules/br-shp-004-picked-weight.md) · [BR-ORD-015](../rules/br-ord-015-maximum-total.md)

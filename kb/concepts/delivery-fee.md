---
type: Noun Concept
title: "delivery fee"
description: "A delivery fee is the money amount charged for delivering an order, fixed once at placement."
tags: [ordering, measure, pricing]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: measure
x-spec-owner-context: ordering
---

# Definition

The [money amount](money-amount.md) charged for delivering an [order](order.md), determined once at placement from the [estimated merchandise total](merchandise-total.md#estimated-merchandise-total).

# Classification

- Concept kind: `measure`
- Owner context: [Ordering](../contexts/ordering.md)

# Structure

- Possible values under [BR-ORD-014](../rules/br-ord-014-delivery-fee.md): `4.90` (490 cents) or `0.00` (0 cents).
- Fixed permanently upon order placement; carried identically into estimated, maximum, and final order totals.

# Governing rules

[BR-ORD-014](../rules/br-ord-014-delivery-fee.md)

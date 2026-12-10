---
type: Noun Concept
title: "merchandise total"
description: "A merchandise total is the estimated, maximum, or final rounded whole-cent sum of exact line amounts for an order."
tags: [ordering, measure, pricing]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: measure
x-spec-owner-context: ordering
---

# Definition

The whole-cent [money amount](money-amount.md) representing the half-up rounded sum of the [exact line amounts](line-amount.md#exact-line-amount) of all [order lines](order-line.md) in an [order](order.md), covering merchandise lines only.

# Classification

- Concept kind: `measure` (stage-bound measure family)
- Owner context: [Ordering](../contexts/ordering.md)

# Structure

One rounding rule ([BR-ORD-011](../rules/br-ord-011-merchandise-total.md)) produces three stage-bound measures:

## estimated merchandise total

Computed at placement from [requested quantities](order-line.md#requested-quantity). Governs the minimum order threshold ([BR-ORD-013](../rules/br-ord-013-minimum-order-value.md)) and [delivery fee](delivery-fee.md) calculation ([BR-ORD-014](../rules/br-ord-014-delivery-fee.md)).

## maximum merchandise total

Computed at placement using requested weight plus [weight tolerance](weight-tolerance.md) for weighed lines and requested piece count for unit lines ([BR-ORD-015](../rules/br-ord-015-maximum-total.md)).

## final merchandise total

Computed at finalization from [picked quantities](shipment-line.md#picked-quantity) ([BR-ORD-016](../rules/br-ord-016-final-total.md)).

# Governing rules

[BR-ORD-011](../rules/br-ord-011-merchandise-total.md) · [BR-ORD-013](../rules/br-ord-013-minimum-order-value.md) · [BR-ORD-014](../rules/br-ord-014-delivery-fee.md) · [BR-ORD-015](../rules/br-ord-015-maximum-total.md) · [BR-ORD-016](../rules/br-ord-016-final-total.md)

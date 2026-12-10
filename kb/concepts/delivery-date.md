---
type: Noun Concept
title: "delivery date"
description: "A delivery date is the calendar day in Shop time requested for order delivery."
tags: [ordering, shipping, temporal, delivery-date, time]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: temporal
x-spec-owner-context: ordering
---

# Definition

The calendar day in [Shop time](order-cut-off.md#shop-time) selected by a [customer](customer.md) for delivering an [order](order.md).

# Classification

- Concept kind: `temporal`
- Owner context: [Ordering](../contexts/ordering.md) (copied to [Shipping](../contexts/shipping.md) via [Order Confirmed](../events/ordering.md#order-confirmed))

# Structure

- Fixed at order placement and permanent for the order's lifetime.
- Determines the order's [order cut-off](order-cut-off.md) ([BR-ORD-007](../rules/br-ord-007-order-cut-off.md)).
- Orders the picking list in [UC-005](../use-cases/uc-005-view-the-picking-list.md) chronologically (earliest delivery date first).

# Governing rules

[BR-ORD-007](../rules/br-ord-007-order-cut-off.md) · [BR-ORD-008](../rules/br-ord-008-placement-before-cut-off.md)

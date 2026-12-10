---
type: Noun Concept
title: "order number"
description: "An order number is the unique Shop identifier correlating an order, its payment, and its shipment."
tags: [ordering, billing, shipping, identifier]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: identifier
x-spec-owner-context: ordering
---

# Definition

The unique identifier assigned by [Ordering](../contexts/ordering.md) when an [order](order.md) is placed.

# Classification

- Concept kind: `identifier`
- Owner context: [Ordering](../contexts/ordering.md) (correlation key across [Billing](../contexts/billing.md), [Shipping](../contexts/shipping.md), and every published business event)

# Structure

- Assigned uniquely at order placement ([UC-001](../use-cases/uc-001-place-an-order.md)); permanent and unique across all orders.
- Present in the common envelope of every business event in [events/](../events/index.md).

# Examples

`O-1001`

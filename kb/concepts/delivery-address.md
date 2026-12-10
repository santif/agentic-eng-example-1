---
type: Noun Concept
title: "delivery address"
description: "A delivery address is the composite destination record holding recipient name, street and number, city, and postcode."
tags: [ordering, shipping, composite, order-content]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: composite
x-spec-owner-context: ordering
---

# Definition

The composite destination record identifying the recipient and postal location for delivering an [order](order.md).

# Classification

- Concept kind: `composite`
- Owner context: [Ordering](../contexts/ordering.md) (copied to [Shipping](../contexts/shipping.md) via [Order Confirmed](../events/ordering.md#order-confirmed))

# Structure

Fixed combination of four required fields:

- `recipient name`
- `street and number`
- `city`
- `postcode`

Fixed permanently upon order placement. Delivery applies uniformly across all postal addresses served by a contracted [carrier](carrier.md). Field completeness is governed by [BR-ORD-022](../rules/br-ord-022-delivery-address-completeness.md).

# Governing rules

[BR-ORD-022](../rules/br-ord-022-delivery-address-completeness.md)

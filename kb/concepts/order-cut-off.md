---
type: Noun Concept
title: "order cut-off"
description: "An order cut-off is the timestamp in Shop time separating ordering, payment, and cancellation from picking."
tags: [ordering, billing, shipping, temporal, time]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:30:00-03:00" }
x-spec-concept-kind: temporal
x-spec-owner-context: ordering
---

# Definition

The timestamp in [Shop time](#shop-time) that concludes the window for placing, paying for, and cancelling an [order](order.md) and opens the window for picking its [shipment](shipment.md).

# Classification

- Concept kind: `temporal`
- Owner context: [Ordering](../contexts/ordering.md) (communicated to [Billing](../contexts/billing.md) via [Order Placed](../events/ordering.md#order-placed) and to [Shipping](../contexts/shipping.md) via [Order Confirmed](../events/ordering.md#order-confirmed))

# Structure

- Derived once at placement as `20:00` Shop time on the calendar day preceding the [delivery date](delivery-date.md) ([BR-ORD-007](../rules/br-ord-007-order-cut-off.md)).
- Permanent for the order's lifetime.
- Boundary convention: the cut-off *has passed* at every instant `now >= order cut-off` (inclusive of `20:00:00`); placement, payment attempts, and customer cancellation require `now < order cut-off`.
- Each bounded context evaluates the cut-off for its own decisions using its own clock in [Shop time](#shop-time).

## Shop time

The single local IANA time zone in which the Shop operates: **`Europe/London`** by default (configurable via `SHOP_TIME_ZONE`, see [ADR-0011](../decisions/adr-0011-shop-time-zone-and-wire-timestamps.md)). Every calendar date and wall-clock cut-off across all four bounded contexts is interpreted in Shop time ([FR-GEN-014](../requirements/general.md#history-and-time)) and serialized on wire contracts in RFC 3339 UTC (`Z`).

# Examples

- Delivery date Wednesday 4 March 2026 (GMT, UTC+0) yields order cut-off Tuesday 3 March 2026 at `20:00` Shop time (`2026-03-03T20:00:00Z`).
- Delivery date Saturday 4 July 2026 (BST, UTC+1) yields order cut-off Friday 3 July 2026 at `20:00` Shop time (`2026-07-03T19:00:00Z`).

# Governing rules

[BR-ORD-007](../rules/br-ord-007-order-cut-off.md) · [BR-ORD-008](../rules/br-ord-008-placement-before-cut-off.md) · [BR-ORD-018](../rules/br-ord-018-customer-cancellation.md) · [BR-BIL-002](../rules/br-bil-002-payment-attempt-window.md) · [BR-BIL-003](../rules/br-bil-003-lapse-of-unpaid-payments.md) · [BR-SHP-002](../rules/br-shp-002-picking-after-cut-off.md)

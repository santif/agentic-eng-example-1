---
type: Noun Concept
title: "notification letter"
description: "A notification letter is a customer-addressed message composed by Notifications for a specific order milestone and queued for e-mail delivery."
tags: [notifications, choice, notification]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: choice
x-spec-owner-context: notifications
---

# Definition

An immutable customer-facing notice composed by [Notifications](../contexts/notifications.md) addressed to a [recipient](recipient.md)'s e-mail address for a single [order number](order-number.md), rendered to an e-mail subject and body in [Shop time](order-cut-off.md#shop-time).

# Classification

- Concept kind: `choice`
- Owner context: [Notifications](../contexts/notifications.md)

# Structure

Every notification letter pairs recipient e-mail address and [order number](order-number.md) with one of nine mutually exclusive content variants:

| Variant | Triggering event | Carries |
| :---- | :---- | :---- |
| `awaiting payment` | [Order Placed](../events/ordering.md#order-placed) | Estimated total, maximum total, and [order cut-off](order-cut-off.md) |
| `attempt declined` | [Payment Declined](../events/billing.md#payment-declined) | [decline reason](payment-attempt.md#decline-reason) and payment [time window](#time-window) |
| `confirmed` | [Order Confirmed](../events/ordering.md#order-confirmed) | Cancellation [time window](#time-window) |
| `cancelled` | [Order Cancelled](../events/ordering.md#order-cancelled) | [cancellation reason](order.md#cancellation-reason) and `0.00` charge confirmation |
| `total finalized` | [Order Total Finalized](../events/ordering.md#order-total-finalized) | Picked line list (including `0`-picked lines) and final total |
| `dispatched` | [Shipment Dispatched](../events/shipping.md#shipment-dispatched) | [carrier](carrier.md) identifier and [tracking number](tracking-number.md) |
| `delivered` | [Shipment Delivered](../events/shipping.md#shipment-delivered) | Delivery timestamp in [Shop time](order-cut-off.md#shop-time) |
| `undelivered` | [Order Undelivered](../events/ordering.md#order-undelivered) | [failure reason](delivery-outcome.md#failure-reason) and refund decision amount (or `0.00`) |
| `refunded` | [Payment Refunded](../events/billing.md#payment-refunded) | Refunded payout amount |

## time window

Closed two-case classification used by `attempt declined` and `confirmed` letters:

- `open until`: carries the retained [order cut-off](order-cut-off.md) when the triggering event's occurrence timestamp strictly precedes cut-off.
- `closed`: states that the window has closed when the triggering event's occurrence timestamp reaches or exceeds cut-off.

# Governing rules

- [BR-NTF-003](../rules/br-ntf-003-window-wording-against-cut-off.md)

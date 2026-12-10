---
type: Noun Concept
title: "recipient"
description: "A recipient tracks what Notifications knows about the customer of an order, including contact details, cut-off time, cancellation state, and any waiting outside news."
tags: [notifications, subject, lifecycle, notification]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: subject
x-spec-owner-context: notifications
---

# Definition

The local per-order contact and eligibility state maintained by [Notifications](../contexts/notifications.md) for a single [order number](order-number.md), holding the customer's e-mail address and [order cut-off](order-cut-off.md) once received from [Order Placed](../events/ordering.md#order-placed).

# Classification

- Concept kind: `subject`
- Owner context: [Notifications](../contexts/notifications.md)

# Structure

- Identified permanently by [order number](order-number.md).
- Retains customer contact tuple `(order number, e-mail address, order cut-off)` once known.

## stage

Three-stage lifecycle partitioning every recipient record:

| Stage | Meaning |
| :---- | :---- |
| `unknown` | An outside event from Billing or Shipping arrived prior to `Order Placed`; contact details are absent and outside news waits in arrival order. |
| `active` | Contact details arrived from `Order Placed`; the order remains open for all customer notices. |
| `of cancelled order` | `Order Cancelled` has been recorded; further `Payment Declined`, `Shipment Dispatched`, and `Shipment Delivered` notices are suppressed while `Payment Refunded` notices remain eligible. |

# Stage properties

| Stage | Complete set of present properties |
| :---- | :---- |
| `unknown` | [order number](order-number.md); ordered list of waiting outside news items (oldest first) |
| `active` | [order number](order-number.md); customer e-mail address; [order cut-off](order-cut-off.md) |
| `of cancelled order` | [order number](order-number.md); customer e-mail address; [order cut-off](order-cut-off.md) |

# Governing rules

- [BR-NTF-001](../rules/br-ntf-001-known-recipient-required.md)
- [BR-NTF-002](../rules/br-ntf-002-cancelled-order-notice-suppression.md)

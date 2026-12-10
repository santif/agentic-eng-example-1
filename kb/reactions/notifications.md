---
type: Reaction Catalog
title: "Notifications reactions"
description: "This catalog specifies the nine asynchronous event reactions owned by Notifications, covering NTF-R001 through NTF-R009."
tags: [notifications, reaction, notification]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:30:00-03:00" }
---

# Overview

[Notifications](../contexts/notifications.md) executes nine reactions (`NTF-R001` through `NTF-R009`) across events published by [Ordering](../contexts/ordering.md), [Billing](../contexts/billing.md), and [Shipping](../contexts/shipping.md). Every reaction handles each distinct event identifier once ([FR-GEN-008](../requirements/general.md#contexts-and-announcements)), receives events from each emitting context in emission order ([FR-GEN-011](../requirements/general.md#contexts-and-announcements)), and records resulting [notification letters](../concepts/notification-letter.md) atomically with the [recipient](../concepts/recipient.md) update for asynchronous e-mail delivery. Notifications announces no business events.

# Reactions

## NTF-R001 Record recipient and awaiting-payment letter

- **Trigger event:** [Order Placed](../events/ordering.md#order-placed)
- **Target subject:** [recipient](../concepts/recipient.md)
- **Required inputs:** Optional stored recipient record matching [order number](../concepts/order-number.md); customer e-mail address, estimated total, maximum total, and [order cut-off](../concepts/order-cut-off.md) from event.
- **Stage behavior:**

| Current recipient state | Action | Output events |
| :---- | :---- | :---- |
| Initial | Create `active` recipient with contact tuple and record `awaiting payment` letter. | — |
| `unknown` (with waiting outside news) | Transition to `active` with contact tuple; record `awaiting payment` letter followed by one letter for each waiting outside news item in arrival order. | — |
| `active` or `of cancelled order` (repeated delivery) | Preserve recipient; record no additional letter. | — |

- **Rules applied:** [BR-NTF-001](../rules/br-ntf-001-known-recipient-required.md), [BR-NTF-003](../rules/br-ntf-003-window-wording-against-cut-off.md)
- **Requirements:** [FR-NTF-001](../requirements/notifications.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-011](../requirements/general.md#contexts-and-announcements)
- **Idempotence:** Repeated `Order Placed` events produce at most one `awaiting payment` letter.

## NTF-R002 Compose payment-declined letter

- **Trigger event:** [Payment Declined](../events/billing.md#payment-declined)
- **Target subject:** [recipient](../concepts/recipient.md)
- **Required inputs:** Optional stored recipient record matching [order number](../concepts/order-number.md); [decline reason](../concepts/payment-attempt.md#decline-reason) and occurrence timestamp from event.
- **Stage behavior:**

| Current recipient state | Action | Output events |
| :---- | :---- | :---- |
| Initial or `unknown` | Create or update `unknown` recipient appending `Payment Declined` to waiting list; record no letter yet. | — |
| `active` | Record `attempt declined` letter carrying decline reason and payment window classified against retained `order cut-off`. | — |
| `of cancelled order` | Preserve recipient; suppress letter. | — |

- **Rules applied:** [BR-NTF-001](../rules/br-ntf-001-known-recipient-required.md), [BR-NTF-002](../rules/br-ntf-002-cancelled-order-notice-suppression.md), [BR-NTF-003](../rules/br-ntf-003-window-wording-against-cut-off.md)
- **Requirements:** [FR-NTF-002](../requirements/notifications.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-011](../requirements/general.md#contexts-and-announcements)
- **Idempotence:** Each distinct `Payment Declined` event identifier produces at most one letter.

## NTF-R003 Compose order-confirmed letter

- **Trigger event:** [Order Confirmed](../events/ordering.md#order-confirmed)
- **Target subject:** [recipient](../concepts/recipient.md)
- **Required inputs:** Optional stored recipient record matching [order number](../concepts/order-number.md); occurrence timestamp from event.
- **Stage behavior:**

| Current recipient state | Action | Output events |
| :---- | :---- | :---- |
| `active` or `of cancelled order` | Record `confirmed` letter carrying cancellation window classified against retained `order cut-off`. | — |
| Initial or `unknown` (unreachable under per-emitter ordering) | Preserve state; record no letter. | — |

- **Rules applied:** [BR-NTF-003](../rules/br-ntf-003-window-wording-against-cut-off.md)
- **Requirements:** [FR-NTF-003](../requirements/notifications.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-011](../requirements/general.md#contexts-and-announcements)
- **Idempotence:** Repeated `Order Confirmed` events produce at most one letter.

## NTF-R004 Record cancellation and compose cancelled letter

- **Trigger event:** [Order Cancelled](../events/ordering.md#order-cancelled)
- **Target subject:** [recipient](../concepts/recipient.md)
- **Required inputs:** Optional stored recipient record matching [order number](../concepts/order-number.md); [cancellation reason](../concepts/order.md#cancellation-reason) from event.
- **Stage behavior:**

| Current recipient state | Action | Output events |
| :---- | :---- | :---- |
| `active` | Transition recipient to `of cancelled order` and record `cancelled` letter stating cancellation reason and `0.00` charge confirmation. | — |
| `of cancelled order` (repeated delivery) | Preserve recipient; record no additional letter. | — |
| Initial or `unknown` (unreachable under per-emitter ordering) | Preserve state; record no letter. | — |

- **Rules applied:** [BR-NTF-002](../rules/br-ntf-002-cancelled-order-notice-suppression.md)
- **Requirements:** [FR-NTF-004](../requirements/notifications.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-011](../requirements/general.md#contexts-and-announcements)
- **Idempotence:** Repeated `Order Cancelled` events produce at most one cancellation letter.

## NTF-R005 Compose order-total-finalized letter

- **Trigger event:** [Order Total Finalized](../events/ordering.md#order-total-finalized)
- **Target subject:** [recipient](../concepts/recipient.md)
- **Required inputs:** Optional stored recipient record matching [order number](../concepts/order-number.md); picked line list and [final total](../concepts/order-total.md#final-total) from event.
- **Stage behavior:**

| Current recipient state | Action | Output events |
| :---- | :---- | :---- |
| `active` or `of cancelled order` | Record `total finalized` letter carrying picked quantities, `0`-picked lines, and final total. | — |
| Initial or `unknown` | Preserve state; record no letter. | — |

- **Requirements:** [FR-NTF-005](../requirements/notifications.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-011](../requirements/general.md#contexts-and-announcements)
- **Idempotence:** Repeated `Order Total Finalized` events produce at most one letter.

## NTF-R006 Compose shipment-dispatched letter

- **Trigger event:** [Shipment Dispatched](../events/shipping.md#shipment-dispatched)
- **Target subject:** [recipient](../concepts/recipient.md)
- **Required inputs:** Optional stored recipient record matching [order number](../concepts/order-number.md); [carrier](../concepts/carrier.md) identifier and [tracking number](../concepts/tracking-number.md) from event.
- **Stage behavior:**

| Current recipient state | Action | Output events |
| :---- | :---- | :---- |
| Initial or `unknown` | Create or update `unknown` recipient appending `Shipment Dispatched` to waiting list; record no letter yet. | — |
| `active` | Record `dispatched` letter carrying carrier identifier and tracking number. | — |
| `of cancelled order` | Preserve recipient; suppress letter. | — |

- **Rules applied:** [BR-NTF-001](../rules/br-ntf-001-known-recipient-required.md), [BR-NTF-002](../rules/br-ntf-002-cancelled-order-notice-suppression.md)
- **Requirements:** [FR-NTF-006](../requirements/notifications.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-011](../requirements/general.md#contexts-and-announcements)
- **Idempotence:** Repeated `Shipment Dispatched` events produce at most one letter.

## NTF-R007 Compose shipment-delivered letter

- **Trigger event:** [Shipment Delivered](../events/shipping.md#shipment-delivered)
- **Target subject:** [recipient](../concepts/recipient.md)
- **Required inputs:** Optional stored recipient record matching [order number](../concepts/order-number.md); delivery timestamp from event.
- **Stage behavior:**

| Current recipient state | Action | Output events |
| :---- | :---- | :---- |
| Initial or `unknown` | Create or update `unknown` recipient appending `Shipment Delivered` to waiting list; record no letter yet. | — |
| `active` | Record `delivered` letter carrying delivery timestamp in [Shop time](../concepts/order-cut-off.md#shop-time). | — |
| `of cancelled order` | Preserve recipient; suppress letter. | — |

- **Rules applied:** [BR-NTF-001](../rules/br-ntf-001-known-recipient-required.md), [BR-NTF-002](../rules/br-ntf-002-cancelled-order-notice-suppression.md)
- **Requirements:** [FR-NTF-007](../requirements/notifications.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-011](../requirements/general.md#contexts-and-announcements)
- **Idempotence:** Repeated `Shipment Delivered` events produce at most one letter.

## NTF-R008 Compose order-undelivered letter

- **Trigger event:** [Order Undelivered](../events/ordering.md#order-undelivered)
- **Target subject:** [recipient](../concepts/recipient.md)
- **Required inputs:** Optional stored recipient record matching [order number](../concepts/order-number.md); [failure reason](../concepts/delivery-outcome.md#failure-reason) and refund amount (or `0.00`) from event.
- **Stage behavior:**

| Current recipient state | Action | Output events |
| :---- | :---- | :---- |
| `active` or `of cancelled order` | Record `undelivered` letter stating failure reason and refund entitlement amount (or `0.00`). | — |
| Initial or `unknown` | Preserve state; record no letter. | — |

- **Requirements:** [FR-NTF-008](../requirements/notifications.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-011](../requirements/general.md#contexts-and-announcements)
- **Idempotence:** Repeated `Order Undelivered` events produce at most one letter.

## NTF-R009 Compose payment-refunded letter

- **Trigger event:** [Payment Refunded](../events/billing.md#payment-refunded)
- **Target subject:** [recipient](../concepts/recipient.md)
- **Required inputs:** Optional stored recipient record matching [order number](../concepts/order-number.md); refunded amount from event.
- **Stage behavior:**

| Current recipient state | Action | Output events |
| :---- | :---- | :---- |
| Initial or `unknown` | Create or update `unknown` recipient appending `Payment Refunded` to waiting list; record no letter yet. | — |
| `active` or `of cancelled order` | Record `refunded` letter carrying the refunded payout amount. | — |

- **Rules applied:** [BR-NTF-001](../rules/br-ntf-001-known-recipient-required.md), [BR-NTF-002](../rules/br-ntf-002-cancelled-order-notice-suppression.md)
- **Requirements:** [FR-NTF-009](../requirements/notifications.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-011](../requirements/general.md#contexts-and-announcements)
- **Idempotence:** Each distinct `Payment Refunded` event identifier produces at most one letter.

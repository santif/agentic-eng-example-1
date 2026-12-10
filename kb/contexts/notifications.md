---
type: Bounded Context
title: "Notifications"
description: "Notifications receives order, payment, and shipment events and composes customer notification letters for asynchronous e-mail delivery."
tags: [notifications, context, notification]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
---

# Purpose

Notifications owns customer communication about order progress. It listens to business events announced by [Ordering](ordering.md), [Billing](billing.md), and [Shipping](shipping.md), tracks each order's [recipient](../concepts/recipient.md) and notification eligibility from its own stored state, and records [notification letters](../concepts/notification-letter.md) for at-least-once e-mail delivery. Notifications exposes no HTTP API and announces no business events.

# Owned terms

- Subjects: [recipient](../concepts/recipient.md)
- Choices: [notification letter](../concepts/notification-letter.md)

# Shared terms

- [money amount](../concepts/money-amount.md) (local currency value for customer notices)
- [quantity](../concepts/quantity.md) (local picked quantity representation for finalized order notices)

# Borrowed terms

- From Ordering: [order number](../concepts/order-number.md), [customer](../concepts/customer.md) e-mail address, [order cut-off](../concepts/order-cut-off.md), [product code](../concepts/product-code.md), [cancellation reason](../concepts/order.md#cancellation-reason)
- From Billing: [decline reason](../concepts/payment-attempt.md#decline-reason), [refunded amount](../concepts/payment.md#refunded-amount)
- From Shipping: [carrier](../concepts/carrier.md) identifier, [tracking number](../concepts/tracking-number.md), [failure reason](../concepts/delivery-outcome.md#failure-reason)

# Decides alone

- Whether recipient details are known or outside events must wait until [Order Placed](../events/ordering.md#order-placed) arrives ([BR-NTF-001](../rules/br-ntf-001-known-recipient-required.md)).
- Whether an outside event is suppressed because the order is already recorded as cancelled ([BR-NTF-002](../rules/br-ntf-002-cancelled-order-notice-suppression.md)).
- Whether a time-window notice states an open deadline or a closed window relative to the retained [order cut-off](../concepts/order-cut-off.md) ([BR-NTF-003](../rules/br-ntf-003-window-wording-against-cut-off.md)).
- Exact subject, text, and per-order delivery order of customer e-mails.

# Reacts to events

Stage matrices reside in [Notifications reactions](../reactions/notifications.md).

| Id | Trigger event | Action | Announces |
| :---- | :---- | :---- | :---- |
| [NTF-R001](../reactions/notifications.md#ntf-r001-record-recipient-and-awaiting-payment-letter) | [Order Placed](../events/ordering.md#order-placed) | Records active recipient, composes awaiting-payment letter, and flushes any waiting notices in arrival order | — |
| [NTF-R002](../reactions/notifications.md#ntf-r002-compose-payment-declined-letter) | [Payment Declined](../events/billing.md#payment-declined) | Composes payment-declined letter with payment window status while active, holds if recipient unknown, suppresses if cancelled | — |
| [NTF-R003](../reactions/notifications.md#ntf-r003-compose-order-confirmed-letter) | [Order Confirmed](../events/ordering.md#order-confirmed) | Composes order-confirmed letter with cancellation window status | — |
| [NTF-R004](../reactions/notifications.md#ntf-r004-record-cancellation-and-compose-cancelled-letter) | [Order Cancelled](../events/ordering.md#order-cancelled) | Marks recipient as cancelled and composes order-cancelled letter confirming `0.00` charge | — |
| [NTF-R005](../reactions/notifications.md#ntf-r005-compose-order-total-finalized-letter) | [Order Total Finalized](../events/ordering.md#order-total-finalized) | Composes finalized-total letter listing picked quantities, zero-picked lines, and final total | — |
| [NTF-R006](../reactions/notifications.md#ntf-r006-compose-shipment-dispatched-letter) | [Shipment Dispatched](../events/shipping.md#shipment-dispatched) | Composes dispatch letter with carrier and tracking number while active, holds if unknown, suppresses if cancelled | — |
| [NTF-R007](../reactions/notifications.md#ntf-r007-compose-shipment-delivered-letter) | [Shipment Delivered](../events/shipping.md#shipment-delivered) | Composes delivery letter with delivery timestamp while active, holds if unknown, suppresses if cancelled | — |
| [NTF-R008](../reactions/notifications.md#ntf-r008-compose-order-undelivered-letter) | [Order Undelivered](../events/ordering.md#order-undelivered) | Composes undelivered letter stating failure reason and refund decision | — |
| [NTF-R009](../reactions/notifications.md#ntf-r009-compose-payment-refunded-letter) | [Payment Refunded](../events/billing.md#payment-refunded) | Composes refund payout letter whether active or cancelled, or holds if recipient unknown | — |

# Functional requirements

See [Notifications requirements](../requirements/notifications.md) (`FR-NTF-001` through `FR-NTF-009`).

# External counterparties

Notifications delivers recorded letters asynchronously through an external SMTP mail service while keeping reaction processing isolated from mail-server outages ([FR-GEN-010](../requirements/general.md#contexts-and-announcements)).

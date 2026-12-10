---
type: Requirement Set
title: "Notifications requirements"
description: "This requirement set specifies the nine customer notification requirements owned by Notifications, covering order placement through refund payout."
tags: [notifications, requirement, notification]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:30:00-03:00" }
---

# Requirements

[Notifications](../contexts/notifications.md) decides eligibility from its own local [recipient](../concepts/recipient.md) state, queues waiting outside events arriving prior to [Order Placed](../events/ordering.md#order-placed) ([BR-NTF-001](../rules/br-ntf-001-known-recipient-required.md)), suppresses post-cancellation decline and shipping notices ([BR-NTF-002](../rules/br-ntf-002-cancelled-order-notice-suppression.md)), classifies action windows against retained [order cut-off](../concepts/order-cut-off.md) ([BR-NTF-003](../rules/br-ntf-003-window-wording-against-cut-off.md)), and records every delivered event identifier once ([FR-GEN-008](../requirements/general.md#contexts-and-announcements)).

| Id | The system must | Use cases / Reactions | Rules |
| :---- | :---- | :---- | :---- |
| FR-NTF-001 | notify the customer upon [Order Placed](../events/ordering.md#order-placed) that the order awaits payment, stating estimated total, maximum total, and order cut-off (and flush any waiting outside events) | [NTF-R001](../reactions/notifications.md#ntf-r001-record-recipient-and-awaiting-payment-letter) | [BR-NTF-001](../rules/br-ntf-001-known-recipient-required.md), [BR-NTF-003](../rules/br-ntf-003-window-wording-against-cut-off.md) |
| FR-NTF-002 | notify the customer upon [Payment Declined](../events/billing.md#payment-declined) with the [decline reason](../concepts/payment-attempt.md#decline-reason) and payment window status while the order stays active prior to cancellation | [NTF-R002](../reactions/notifications.md#ntf-r002-compose-payment-declined-letter) | [BR-NTF-001](../rules/br-ntf-001-known-recipient-required.md), [BR-NTF-002](../rules/br-ntf-002-cancelled-order-notice-suppression.md), [BR-NTF-003](../rules/br-ntf-003-window-wording-against-cut-off.md) |
| FR-NTF-003 | notify the customer upon [Order Confirmed](../events/ordering.md#order-confirmed) with the cancellation deadline or closed-window status | [NTF-R003](../reactions/notifications.md#ntf-r003-compose-order-confirmed-letter) | [BR-NTF-003](../rules/br-ntf-003-window-wording-against-cut-off.md) |
| FR-NTF-004 | notify the customer upon [Order Cancelled](../events/ordering.md#order-cancelled) with the [cancellation reason](../concepts/order.md#cancellation-reason) and `0.00` charge confirmation, superseding any earlier shipping notice | [NTF-R004](../reactions/notifications.md#ntf-r004-record-cancellation-and-compose-cancelled-letter) | [BR-NTF-002](../rules/br-ntf-002-cancelled-order-notice-suppression.md) |
| FR-NTF-005 | notify the customer upon [Order Total Finalized](../events/ordering.md#order-total-finalized) with picked quantities, `0`-picked lines, and final total | [NTF-R005](../reactions/notifications.md#ntf-r005-compose-order-total-finalized-letter) | |
| FR-NTF-006 | notify the customer upon [Shipment Dispatched](../events/shipping.md#shipment-dispatched) with carrier and tracking number while the order stays active prior to cancellation | [NTF-R006](../reactions/notifications.md#ntf-r006-compose-shipment-dispatched-letter) | [BR-NTF-001](../rules/br-ntf-001-known-recipient-required.md), [BR-NTF-002](../rules/br-ntf-002-cancelled-order-notice-suppression.md) |
| FR-NTF-007 | notify the customer upon [Shipment Delivered](../events/shipping.md#shipment-delivered) with delivery timestamp while the order stays active prior to cancellation | [NTF-R007](../reactions/notifications.md#ntf-r007-compose-shipment-delivered-letter) | [BR-NTF-001](../rules/br-ntf-001-known-recipient-required.md), [BR-NTF-002](../rules/br-ntf-002-cancelled-order-notice-suppression.md) |
| FR-NTF-008 | notify the customer upon [Order Undelivered](../events/ordering.md#order-undelivered) with [failure reason](../concepts/delivery-outcome.md#failure-reason) and refund decision amount | [NTF-R008](../reactions/notifications.md#ntf-r008-compose-order-undelivered-letter) | |
| FR-NTF-009 | notify the customer upon [Payment Refunded](../events/billing.md#payment-refunded) with the refunded payout amount | [NTF-R009](../reactions/notifications.md#ntf-r009-compose-payment-refunded-letter) | [BR-NTF-001](../rules/br-ntf-001-known-recipient-required.md), [BR-NTF-002](../rules/br-ntf-002-cancelled-order-notice-suppression.md) |

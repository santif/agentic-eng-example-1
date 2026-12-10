---
type: Event Catalog
title: "Billing events"
description: "This catalog specifies the six published business events announced by Billing: Payment Authorized, Payment Declined, Payment Lapsed, Payment Captured, Payment Voided, and Payment Refunded."
tags: [billing, event]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
---

# Common envelope

Every business event announced by [Billing](../contexts/billing.md) carries exclusively Shop-level financial facts ([FR-BIL-009](../requirements/billing.md)) with:

- Event identifier (unique identifier supporting idempotent consumption, [FR-GEN-008](../requirements/general.md#contexts-and-announcements))
- [order number](../concepts/order-number.md)
- Occurrence timestamp in [Shop time](../concepts/order-cut-off.md#shop-time)

# Events

## Payment Authorized

**Means:** The [payment provider](../concepts/payment-provider.md) reserved the order's [maximum total](../concepts/order-total.md#maximum-total) and the payment entered stage `authorized`.

**Announced in:** [UC-002](../use-cases/uc-002-pay-for-an-order.md); [UC-004](../use-cases/uc-004-lapse-an-unpaid-payment.md) extension 1a (when an active attempt initiated prior to cut-off on an open payment awaiting payment settles as `authorized`); [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation) (when a pending cancellation reconciles a late `authorized` reply prior to immediately voiding the authorization).

**Carries:** [authorized amount](../concepts/payment.md#authorized-amount).

**Heard by:** [Ordering](../contexts/ordering.md) ([ORD-R001](../reactions/ordering.md#ord-r001-confirm-order)).

## Payment Declined

**Means:** A [payment attempt](../concepts/payment-attempt.md) received a decline reply; the payment remains `open`.

**Announced in:** [UC-002](../use-cases/uc-002-pay-for-an-order.md); [UC-004](../use-cases/uc-004-lapse-an-unpaid-payment.md) extension 1a (when an active attempt initiated prior to cut-off on an open payment awaiting payment—distinct from holding a pending cancellation—settles as `declined` at or after cut-off).

**Carries:** [decline reason](../concepts/payment-attempt.md#decline-reason).

**Heard by:** [Ordering](../contexts/ordering.md) ([ORD-R008](../reactions/ordering.md#ord-r008-record-billing-fact)); [Notifications](../contexts/notifications.md) ([NTF-R002](../reactions/notifications.md#ntf-r002-compose-payment-declined-letter), [FR-NTF-002](../requirements/notifications.md)).

## Payment Lapsed

**Means:** The [order cut-off](../concepts/order-cut-off.md) passed while the payment awaited payment with every prior attempt settled as `declined`; the payment entered terminal stage `lapsed`.

**Announced in:** [UC-004](../use-cases/uc-004-lapse-an-unpaid-payment.md)

**Carries:** Envelope fields only.

**Heard by:** [Ordering](../contexts/ordering.md) ([ORD-R002](../reactions/ordering.md#ord-r002-cancel-lapsed-payment-order)).

## Payment Captured

**Means:** Billing settled the [final total](../concepts/order-total.md#final-total) from the authorization, released the remaining balance, and moved the payment to stage `captured`.

**Announced in:** [BIL-R003](../reactions/billing.md#bil-r003-capture-payment) (triggered by [Order Total Finalized](ordering.md#order-total-finalized))

**Carries:** [captured amount](../concepts/payment.md#captured-amount); [released amount](../concepts/payment.md#released-amount) (`authorized amount - captured amount`).

**Heard by:** [Ordering](../contexts/ordering.md) ([ORD-R008](../reactions/ordering.md#ord-r008-record-billing-fact)).

## Payment Voided

**Means:** Billing released the full [authorized amount](../concepts/payment.md#authorized-amount) following order cancellation and moved the payment to terminal stage `voided`.

**Announced in:** [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation) (triggered by [Order Cancelled](ordering.md#order-cancelled) on an authorized payment, including immediate void after a late `authorized` reply on a pending cancellation)

**Carries:** [released amount](../concepts/payment.md#released-amount) (equal to the prior authorized amount).

**Heard by:** [Ordering](../contexts/ordering.md) ([ORD-R008](../reactions/ordering.md#ord-r008-record-billing-fact)).

## Payment Refunded

**Means:** The payment provider executed payout for one granted [refund](../concepts/refund.md).

**Announced in:** [BIL-R004](../reactions/billing.md#bil-r004-pay-refund) (upon payout settlement, including provider status-inquiry reconciliation) or [BIL-R003](../reactions/billing.md#bil-r003-capture-payment) (upon settling refunds held during capture)

**Carries:** [refund reference](../concepts/refund-reference.md); refunded [money amount](../concepts/money-amount.md) for this payout; cumulative [refunded amount](../concepts/payment.md#refunded-amount) on the payment at emission time.

**Heard by:** [Ordering](../contexts/ordering.md) ([ORD-R009](../reactions/ordering.md#ord-r009-record-refund-payout)); [Notifications](../contexts/notifications.md) ([NTF-R009](../reactions/notifications.md#ntf-r009-compose-payment-refunded-letter), [FR-NTF-009](../requirements/notifications.md)).

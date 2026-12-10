---
type: Bounded Context
title: "Billing"
description: "Billing manages payment authorizations, captures, voids, refund payouts, and payment provider reconciliation."
tags: [billing, context]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
---

# Purpose

Billing owns financial execution for each order: opening a payment for the maximum total, executing authorization attempts, capturing the final total, voiding authorizations upon cancellation, paying granted refunds within the captured limit, and reconciling timed-out instructions with the [payment provider](../concepts/payment-provider.md).

# Owned terms

- Roles: [payment provider](../concepts/payment-provider.md)
- Subjects and parts: [payment](../concepts/payment.md), [payment attempt](../concepts/payment-attempt.md)
- Identifiers: [payment method](../concepts/payment-method.md)
- Properties: [authorized amount](../concepts/payment.md#authorized-amount), [captured amount](../concepts/payment.md#captured-amount), [released amount](../concepts/payment.md#released-amount), [refunded amount](../concepts/payment.md#refunded-amount), [decline reason](../concepts/payment-attempt.md#decline-reason)

# Shared terms

- [money amount](../concepts/money-amount.md) (shared unit with Ordering)
- [request identifier](../concepts/request-identifier.md) (shared across all contexts)

# Borrowed terms

- From Ordering: [order](../concepts/order.md) (referenced strictly by [order number](../concepts/order-number.md)), [customer](../concepts/customer.md) identifier (owner check under [BR-GEN-002](../rules/br-gen-002-own-orders-only.md)), [order cut-off](../concepts/order-cut-off.md), [maximum total](../concepts/order-total.md#maximum-total), [final total](../concepts/order-total.md#final-total), and [refund](../concepts/refund.md) (referenced strictly by [refund reference](../concepts/refund-reference.md) and payout amount).

Billing makes all decisions strictly from these identifiers, timestamps, and monetary amounts.

# Decides alone

- Eligibility of each payment attempt against stage, pending attempts, requester ownership, and cut-off.
- Whether an open payment lapses when the cut-off passes.
- Compliance of each capture against the authorized amount and of each refund payout against the captured amount.
- Provider instruction status reconciliation across authorization, void, capture, and refund operations.

# Handles requests

| Request | Actor | Use case |
| :---- | :---- | :---- |
| Pay for an order | [customer](../concepts/customer.md) | [UC-002](../use-cases/uc-002-pay-for-an-order.md) |

# Reacts to events

Stage matrices reside in [Billing reactions](../reactions/billing.md).

| Id | Trigger event | Action | Announces |
| :---- | :---- | :---- | :---- |
| [BIL-R001](../reactions/billing.md#bil-r001-open-payment) | [Order Placed](../events/ordering.md#order-placed) | Opens payment in `open` for customer, maximum total, and cut-off | — |
| [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation) | [Order Cancelled](../events/ordering.md#order-cancelled) | Closes open payment or voids authorized payment (reconciling any active `awaiting reply` attempt first) | [Payment Authorized](../events/billing.md#payment-authorized) then [Payment Voided](../events/billing.md#payment-voided) on late authorization; [Payment Voided](../events/billing.md#payment-voided) when already authorized; — when closed |
| [BIL-R003](../reactions/billing.md#bil-r003-capture-payment) | [Order Total Finalized](../events/ordering.md#order-total-finalized) | Captures final total within authorization (or releases full authorization at `0.00`), releases remainder, pays held refunds | [Payment Captured](../events/billing.md#payment-captured), plus [Payment Refunded](../events/billing.md#payment-refunded) per paid held refund |
| [BIL-R004](../reactions/billing.md#bil-r004-pay-refund) | [Refund Granted](../events/ordering.md#refund-granted) | Pays refund from captured payment within captured limit, or holds refund while capture awaits provider settlement | [Payment Refunded](../events/billing.md#payment-refunded) once paid |

# Acts when time passes

| Trigger | Action | Use case |
| :---- | :---- | :---- |
| Shop time reaches or exceeds an open payment's [order cut-off](../concepts/order-cut-off.md) | Lapses payment once all attempts settle as declined while open for payment | [UC-004](../use-cases/uc-004-lapse-an-unpaid-payment.md) |

# Announces

[Payment Authorized](../events/billing.md#payment-authorized) · [Payment Declined](../events/billing.md#payment-declined) · [Payment Lapsed](../events/billing.md#payment-lapsed) · [Payment Captured](../events/billing.md#payment-captured) · [Payment Voided](../events/billing.md#payment-voided) · [Payment Refunded](../events/billing.md#payment-refunded)

# Functional requirements

See [Billing requirements](../requirements/billing.md) (`FR-BIL-001` through `FR-BIL-009`).

# External counterparties

Billing is the sole context communicating with the [payment provider](../concepts/payment-provider.md). Provider replies may experience latency or timeout while remaining final once settled. Billing translates provider operations into Shop terms and keeps [payment method](../concepts/payment-method.md) references private to Billing.

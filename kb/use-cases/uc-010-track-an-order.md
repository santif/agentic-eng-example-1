---
type: Use Case
title: "UC-010 Track an order"
description: "Customer retrieves the consolidated order, line, total, payment, shipment, refund, and event history view."
tags: [ordering, query]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T21:47:47Z" }
x-spec-id: UC-010
x-spec-operation-kind: query
x-spec-trigger: actor
x-spec-validation-mode: read-only
---

# Goal

A [customer](../concepts/customer.md) inspects the consolidated status, line breakdown, totals, payment state, shipment tracking, refunds, and chronological event history of one [order](../concepts/order.md).

# Actors and context

- Primary actor: [customer](../concepts/customer.md)
- Owning context: [Ordering](../contexts/ordering.md)

# Trigger

The [customer](../concepts/customer.md) requests the tracking view for an [order number](../concepts/order-number.md).

# Required inputs

- Trigger inputs: authenticated [customer](../concepts/customer.md) identifier, [order number](../concepts/order-number.md).
- Reference inputs: current [Shop time](../concepts/order-cut-off.md#shop-time); Ordering's stored [order](../concepts/order.md) and tracking view records.

# Preconditions

The [customer](../concepts/customer.md) is authenticated ([FR-GEN-001](../requirements/general.md#requesters)).

# Main success scenario

1. Ordering verifies that the [order number](../concepts/order-number.md) identifies a stored [order](../concepts/order.md) belonging to this [customer](../concepts/customer.md) ([BR-GEN-002](../rules/br-gen-002-own-orders-only.md)).
2. Ordering returns the consolidated view:

| Section | Fields returned | Source |
| :---- | :---- | :---- |
| Order | [order number](../concepts/order-number.md), stage, [cancellation reason](../concepts/order.md#cancellation-reason) when cancelled, [delivery date](../concepts/delivery-date.md), [delivery address](../concepts/delivery-address.md), optional `delivery note` when supplied at placement, [order cut-off](../concepts/order-cut-off.md), cancellation eligibility (`now < cut-off` and stage in `awaiting payment` or `confirmed`) | Ordering |
| Lines | [product code](../concepts/product-code.md), product name, [requested quantity](../concepts/order-line.md#requested-quantity), [agreed price](../concepts/order-line.md#agreed-price), [estimated line amount](../concepts/line-amount.md#estimated-line-amount); once finalized, [picked quantity](../concepts/shipment-line.md#picked-quantity) and [final line amount](../concepts/line-amount.md#final-line-amount) | Ordering; [Shipment Picked](../events/shipping.md#shipment-picked) |
| Totals | [delivery fee](../concepts/delivery-fee.md), [estimated total](../concepts/order-total.md#estimated-total), [maximum total](../concepts/order-total.md#maximum-total); once finalized, [final total](../concepts/order-total.md#final-total) | Ordering |
| Payment | Displayed payment status from the closed five-case set (`open`, `authorized`, `captured`, `voided`, or `closed at 0.00` — where any `cancelled` order settled at `0.00` prior to authorization displays `closed at 0.00` uniformly whether Billing reached `closed` or `lapsed`, and where Billing internal escalation stages `capture failed` or `void failed` announce no event and therefore continue displaying `authorized` until staff resolve settlement), latest [decline reason](../concepts/payment-attempt.md#decline-reason) (updated in Billing emission order), [authorized amount](../concepts/payment.md#authorized-amount), [captured amount](../concepts/payment.md#captured-amount), [released amount](../concepts/payment.md#released-amount), cumulative [refunded amount](../concepts/payment.md#refunded-amount) | [ORD-R001](../reactions/ordering.md#ord-r001-confirm-order), [ORD-R002](../reactions/ordering.md#ord-r002-cancel-lapsed-payment-order), [ORD-R008](../reactions/ordering.md#ord-r008-record-billing-fact), [ORD-R009](../reactions/ordering.md#ord-r009-record-refund-payout) |
| Shipment | [carrier](../concepts/carrier.md), [tracking number](../concepts/tracking-number.md), [delivery outcome](../concepts/delivery-outcome.md) (shown exclusively for `dispatched`, `delivered`, and `undelivered` orders) | [ORD-R005](../reactions/ordering.md#ord-r005-record-dispatch), [ORD-R006](../reactions/ordering.md#ord-r006-record-delivery), [ORD-R007](../reactions/ordering.md#ord-r007-record-delivery-failure) |
| Refunds | Each [refund](../concepts/refund.md): [refund reference](../concepts/refund-reference.md), amount, cause, stage (`granted` or `paid`) | Ordering; [ORD-R009](../reactions/ordering.md#ord-r009-record-refund-payout) |
| History | Chronological list (oldest first) of all reflected events with timestamps, plus latest reflected event timestamp ([FR-GEN-012](../requirements/general.md#history-and-time), [FR-GEN-013](../requirements/general.md#history-and-time)) | All reflected events |

# Extensions

- **1a. Order number differs from every stored order of this customer.** Ordering returns the uniform order-ownership refusal ([BR-GEN-002](../rules/br-gen-002-own-orders-only.md)).

# Refusal outcomes

| Refusal outcome | Triggering rule | State impact | Output events |
| :---- | :---- | :---- | :---- |
| Uniform order-ownership refusal | [BR-GEN-002](../rules/br-gen-002-own-orders-only.md) | Read-only | — |

# What the view promises

- Domain state stays intact.
- The view reflects every event processed by Ordering up to the displayed latest-event timestamp; recent Billing or Shipping events appear automatically upon arrival.
- Displayed data stays internally coherent: final totals appear strictly alongside picked quantities, tracking numbers appear exclusively on `dispatched`, `delivered`, and `undelivered` orders, cumulative refunded amounts stay order-preserving across `Payment Refunded` settlement orders, and payment facts recorded by [ORD-R008](../reactions/ordering.md#ord-r008-record-billing-fact) preserve the forward-only order stage ([FR-GEN-009](../requirements/general.md#contexts-and-announcements)).

# Rules applied

[BR-GEN-002](../rules/br-gen-002-own-orders-only.md)

# Requirements

[FR-ORD-012](../requirements/ordering.md) · [FR-GEN-001](../requirements/general.md#requesters) · [FR-GEN-002](../requirements/general.md#requesters) · [FR-GEN-003](../requirements/general.md#requesters) · [FR-GEN-009](../requirements/general.md#contexts-and-announcements) · [FR-GEN-012](../requirements/general.md#history-and-time) · [FR-GEN-013](../requirements/general.md#history-and-time)

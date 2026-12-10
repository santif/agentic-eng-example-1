---
type: Use Case
title: "UC-003 Cancel an order"
description: "Customer cancels an order strictly prior to its cut-off at 0.00 charge."
tags: [ordering, command, lifecycle]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T12:05:00-03:00" }
x-spec-id: UC-003
x-spec-operation-kind: command
x-spec-trigger: actor
x-spec-validation-mode: short-circuit
---

# Goal

A [customer](../concepts/customer.md) cancels an [order](../concepts/order.md) strictly prior to its [order cut-off](../concepts/order-cut-off.md) so customer charge remains `0.00` and fulfillment halts prior to carrier handover.

# Actors and context

- Primary actor: [customer](../concepts/customer.md)
- Owning context: [Ordering](../contexts/ordering.md)

# Trigger

The [customer](../concepts/customer.md) submits a cancellation request specifying [request identifier](../concepts/request-identifier.md) and [order number](../concepts/order-number.md).

# Required inputs

- Trigger inputs: authenticated [customer](../concepts/customer.md) identifier, [request identifier](../concepts/request-identifier.md), [order number](../concepts/order-number.md).
- Reference inputs: current [Shop time](../concepts/order-cut-off.md#shop-time); stored [order](../concepts/order.md) record; recorded prior requests for this requester.

# Preconditions

The [customer](../concepts/customer.md) is authenticated ([FR-GEN-001](../requirements/general.md#requesters)).

# Main success scenario

1. Ordering verifies [request identifier](../concepts/request-identifier.md) idempotence ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md)).
2. Ordering verifies that the [order number](../concepts/order-number.md) identifies a stored [order](../concepts/order.md) belonging to this [customer](../concepts/customer.md) ([BR-GEN-002](../rules/br-gen-002-own-orders-only.md)), stage `awaiting payment` or `confirmed`, and `now <` [order cut-off](../concepts/order-cut-off.md) ([BR-ORD-018](../rules/br-ord-018-customer-cancellation.md)).
3. Ordering transitions the order to `cancelled` with [cancellation reason](../concepts/order.md#cancellation-reason) `customer request` and cancellation timestamp.
4. Ordering returns cancellation confirmation synchronously to the customer—confirming `0.00` charge—and announces [Order Cancelled](../events/ordering.md#order-cancelled).

# Extensions

- **1a. Repeated request with identical request details.** Ordering returns the original cancellation confirmation while preserving state ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md)).
- **1b. Request identifier reused with conflicting request details.** Ordering refuses with a request-identifier conflict while preserving state.
- **2a. Order number differs from every stored order of this customer.** Ordering returns the uniform order-ownership refusal while preserving state ([BR-GEN-002](../rules/br-gen-002-own-orders-only.md)).
- **2b. Order already stands in stage `cancelled`.** Ordering returns cancellation confirmation locally with the recorded cancellation reason and `0.00` charge confirmation while preserving state.
- **2c. Order stage is `finalized`, `dispatched`, `delivered`, or `undelivered`.** Ordering refuses cancellation locally with `order-stage-too-late` (checked prior to cut-off so post-picking stages report their exact stage refusal) while preserving the order.
- **2d. Order stage is `awaiting payment` or `confirmed` and cut-off is reached (`now >= order cut-off`).** Ordering refuses cancellation locally with `order-cut-off-reached` while preserving the order.

# Refusal outcomes

| Refusal outcome | Triggering rule | State impact | Output events |
| :---- | :---- | :---- | :---- |
| Request identifier conflict | [BR-GEN-001](../rules/br-gen-001-repeated-requests.md) | Preserved | — |
| Uniform order-ownership refusal | [BR-GEN-002](../rules/br-gen-002-own-orders-only.md) | Preserved | — |
| Order stage requires `awaiting payment` or `confirmed` | [BR-ORD-018](../rules/br-ord-018-customer-cancellation.md) | Preserved | — |
| Order cut-off reached | [BR-ORD-018](../rules/br-ord-018-customer-cancellation.md) | Preserved | — |

# What happens next

| Trigger event | Consumer | Reaction / Action | Announces |
| :---- | :---- | :---- | :---- |
| [Order Cancelled](../events/ordering.md#order-cancelled) | [Billing](../contexts/billing.md) | [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation): closes open payment or voids authorized payment | [Payment Voided](../events/billing.md#payment-voided) when authorized |
| [Order Cancelled](../events/ordering.md#order-cancelled) | [Shipping](../contexts/shipping.md) | [SHP-R002](../reactions/shipping.md#shp-r002-cancel-shipment-before-handover): cancels awaiting-picking or picked shipment prior to carrier handover; escalates post-handover shipment to manual parcel recovery | — |
| [Order Cancelled](../events/ordering.md#order-cancelled) | Notifications | Sends cancellation notice with `0.00` charge confirmation ([FR-NTF-004](../requirements/notifications.md)) | — |
| [Payment Voided](../events/billing.md#payment-voided) | [Ordering](../contexts/ordering.md) | [ORD-R008](../reactions/ordering.md#ord-r008-record-billing-fact): records [released amount](../concepts/payment.md#released-amount) in customer view | — |

Concurrent authorization and cancellation converge under [ORD-R001](../reactions/ordering.md#ord-r001-confirm-order) and [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation) to order `cancelled`, payment `voided`, and customer charge `0.00`. If carrier handover in [UC-007](uc-007-dispatch-a-shipment.md) completes prior to `Order Cancelled` reaching Shipping, Shipping preserves `dispatched` and escalates to manual parcel recovery while Ordering stays `cancelled` and Billing voids authorization so the customer charge remains `0.00` (see [Cross-context timing scenarios](../overview/order-journey.md#cross-context-timing-scenarios)).

# Rules applied

[BR-ORD-018](../rules/br-ord-018-customer-cancellation.md) · [BR-GEN-001](../rules/br-gen-001-repeated-requests.md) · [BR-GEN-002](../rules/br-gen-002-own-orders-only.md)

# Downstream rules

[BR-BIL-006](../rules/br-bil-006-payment-of-a-cancelled-order.md) · [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md) · [BR-SHP-012](../rules/br-shp-012-shipment-of-a-cancelled-order.md)

# Requirements

[FR-ORD-007](../requirements/ordering.md) · [FR-GEN-001](../requirements/general.md#requesters) · [FR-GEN-002](../requirements/general.md#requesters) · [FR-GEN-003](../requirements/general.md#requesters)

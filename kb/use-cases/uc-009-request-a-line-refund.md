---
type: Use Case
title: "UC-009 Request a line refund"
description: "Customer obtains an automated refund grant for an eligible delivered order line within 48 hours of delivery."
tags: [ordering, command, refund]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-id: UC-009
x-spec-operation-kind: command
x-spec-trigger: actor
x-spec-validation-mode: short-circuit
---

# Goal

A [customer](../concepts/customer.md) obtains an automated line [refund](../concepts/refund.md) grant in stage `granted` equal to the positive [final line amount](../concepts/line-amount.md#final-line-amount) of one delivered [order line](../concepts/order-line.md); financial payout (`paid`) follows asynchronously in [Billing](../contexts/billing.md).

# Actors and context

- Primary actor: [customer](../concepts/customer.md)
- Owning context: [Ordering](../contexts/ordering.md)

# Trigger

The [customer](../concepts/customer.md) submits a line refund request specifying [request identifier](../concepts/request-identifier.md), [order number](../concepts/order-number.md), [product code](../concepts/product-code.md), and [refund reason](../concepts/refund.md#refund-reason) (`damaged`, `poor quality`, or `wrong product`).

# Required inputs

- Trigger inputs: authenticated [customer](../concepts/customer.md) identifier, [request identifier](../concepts/request-identifier.md), [order number](../concepts/order-number.md), [product code](../concepts/product-code.md), [refund reason](../concepts/refund.md#refund-reason).
- Reference inputs: current [Shop time](../concepts/order-cut-off.md#shop-time); stored [order](../concepts/order.md) record with granted refunds; recorded prior requests for this requester; next unique [refund reference](../concepts/refund-reference.md).

# Preconditions

The [customer](../concepts/customer.md) is authenticated ([FR-GEN-001](../requirements/general.md#requesters)).

# Main success scenario

1. Ordering verifies [request identifier](../concepts/request-identifier.md) idempotence ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md)).
2. Ordering verifies that the [order number](../concepts/order-number.md) identifies a stored [order](../concepts/order.md) belonging to this [customer](../concepts/customer.md) ([BR-GEN-002](../rules/br-gen-002-own-orders-only.md)) and that the submitted [refund reason](../concepts/refund.md#refund-reason) belongs to the closed set (`damaged`, `poor quality`, or `wrong product`).
3. Ordering verifies all four conditions of [BR-ORD-021](../rules/br-ord-021-line-refund.md): stage `delivered`, `delivery time <= now <= delivery time + 48 hours` (48 elapsed hours in Shop time), matching [order line](../concepts/order-line.md) exists with [final line amount](../concepts/line-amount.md#final-line-amount) `>= 0.01`, and this request is the first granted line [refund](../concepts/refund.md) for that [product code](../concepts/product-code.md) on this order (prior refused submissions preserve eligibility for a fresh submission within the window).
4. Ordering assigns a [refund reference](../concepts/refund-reference.md) and records the line refund in stage `granted` for the line's final line amount.
5. Ordering returns the granted refund reference, stage `granted`, and amount synchronously to the customer (distinct from Billing's subsequent monetary payout) and announces [Refund Granted](../events/ordering.md#refund-granted).

# Extensions

- **1a. Repeated request with identical request details.** Ordering returns the previously granted refund while preserving state ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md)).
- **1b. Request identifier reused with conflicting request details.** Ordering refuses with a request-identifier conflict while preserving state.
- **2a. Order number differs from every stored order of this customer.** Ordering returns the uniform order-ownership refusal while preserving state ([BR-GEN-002](../rules/br-gen-002-own-orders-only.md)).
- **2b. Refund reason differs from `damaged`, `poor quality`, and `wrong product`.** Ordering refuses locally while preserving state ([refund reason](../concepts/refund.md#refund-reason)).
- **3a. Any eligibility condition of [BR-ORD-021](../rules/br-ord-021-line-refund.md) is violated.** Ordering refuses locally, naming the violated condition, while preserving state and keeping the line eligible for a fresh submission if a transient condition (such as awaiting [Shipment Delivered](../events/shipping.md#shipment-delivered)) later clears within 48 hours.

# Refusal outcomes

| Refusal outcome | Triggering rule | State impact | Output events |
| :---- | :---- | :---- | :---- |
| Request identifier conflict | [BR-GEN-001](../rules/br-gen-001-repeated-requests.md) | Preserved | — |
| Uniform order-ownership refusal | [BR-GEN-002](../rules/br-gen-002-own-orders-only.md) | Preserved | — |
| Refund reason requires `damaged`, `poor quality`, or `wrong product` | [refund reason](../concepts/refund.md#refund-reason) | Preserved | — |
| Order stage requires `delivered` | [BR-ORD-021](../rules/br-ord-021-line-refund.md) | Preserved | — |
| Line refund 48-hour window elapsed | [BR-ORD-021](../rules/br-ord-021-line-refund.md) | Preserved | — |
| Product code differs from every order line | [BR-ORD-021](../rules/br-ord-021-line-refund.md) | Preserved | — |
| Line final line amount equals `0.00` | [BR-ORD-021](../rules/br-ord-021-line-refund.md) | Preserved | — |
| Line already granted a refund | [BR-ORD-021](../rules/br-ord-021-line-refund.md) | Preserved | — |

# What happens next

| Trigger event | Consumer | Reaction / Action | Announces |
| :---- | :---- | :---- | :---- |
| [Refund Granted](../events/ordering.md#refund-granted) | [Billing](../contexts/billing.md) | [BIL-R004](../reactions/billing.md#bil-r004-pay-refund): executes refund payout within captured amount | [Payment Refunded](../events/billing.md#payment-refunded) |
| [Payment Refunded](../events/billing.md#payment-refunded) | [Ordering](../contexts/ordering.md) | [ORD-R009](../reactions/ordering.md#ord-r009-record-refund-payout): marks refund `paid` and updates view | — |
| [Payment Refunded](../events/billing.md#payment-refunded) | Notifications | Sends refund payout notice ([FR-NTF-009](../requirements/notifications.md)) | — |

# Rules applied

[BR-ORD-021](../rules/br-ord-021-line-refund.md) · [BR-GEN-001](../rules/br-gen-001-repeated-requests.md) · [BR-GEN-002](../rules/br-gen-002-own-orders-only.md)

# Downstream rules

[BR-BIL-007](../rules/br-bil-007-refund-limit.md) · [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)

# Requirements

[FR-ORD-011](../requirements/ordering.md) · [FR-GEN-001](../requirements/general.md#requesters) · [FR-GEN-002](../requirements/general.md#requesters) · [FR-GEN-003](../requirements/general.md#requesters)

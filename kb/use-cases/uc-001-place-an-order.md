---
type: Use Case
title: "UC-001 Place an order"
description: "Customer submits products, quantities, delivery date, and address and receives the order number, agreed prices, estimated line amounts, delivery fee, totals, and cut-off."
tags: [ordering, command, pricing, order-content]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T21:47:47Z" }
x-spec-id: UC-001
x-spec-operation-kind: command
x-spec-trigger: actor
x-spec-validation-mode: accumulate
---

# Goal

A [customer](../concepts/customer.md) submits an order specification and receives the assigned [order number](../concepts/order-number.md), per-line [agreed prices](../concepts/order-line.md#agreed-price) and [estimated line amounts](../concepts/line-amount.md#estimated-line-amount), [delivery fee](../concepts/delivery-fee.md), [estimated total](../concepts/order-total.md#estimated-total), [maximum total](../concepts/order-total.md#maximum-total), and [order cut-off](../concepts/order-cut-off.md).

# Actors and context

- Primary actor: [customer](../concepts/customer.md)
- Owning context: [Ordering](../contexts/ordering.md)

# Trigger

The [customer](../concepts/customer.md) submits an order request carrying a [request identifier](../concepts/request-identifier.md), [delivery date](../concepts/delivery-date.md), [delivery address](../concepts/delivery-address.md), an optional `delivery note`, and an ordered list of requested lines (each specifying a [product code](../concepts/product-code.md) and a [requested quantity](../concepts/order-line.md#requested-quantity)).

# Required inputs

- Trigger inputs: authenticated [customer](../concepts/customer.md) identifier and customer e-mail address, [request identifier](../concepts/request-identifier.md), [delivery date](../concepts/delivery-date.md), [delivery address](../concepts/delivery-address.md), optional `delivery note`, requested lines.
- Reference inputs: current [Shop time](../concepts/order-cut-off.md#shop-time); current product catalogue (product name, [offer status](../concepts/product.md#offer-status), [selling method](../concepts/product.md#selling-method), current [product price](../concepts/product-price.md)); recorded prior requests for this requester; next unique [order number](../concepts/order-number.md).

# Preconditions

The [customer](../concepts/customer.md) is authenticated ([FR-GEN-001](../requirements/general.md#requesters)).

# Main success scenario

1. Ordering verifies [request identifier](../concepts/request-identifier.md) idempotence ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md)); an absent `delivery note` is omitted from request comparison so retries of earlier requests without a note match identically.
2. Ordering validates all content rules together (`accumulate` phase): populated line list ([BR-ORD-002](../rules/br-ord-002-at-least-one-order-line.md)), distinct [product codes](../concepts/product-code.md) ([BR-ORD-003](../rules/br-ord-003-one-line-per-product.md)), products `on offer` ([BR-ORD-004](../rules/br-ord-004-products-on-offer.md)), quantity bounds ([BR-ORD-005](../rules/br-ord-005-requested-weight.md), [BR-ORD-006](../rules/br-ord-006-requested-piece-count.md)), measure-kind match against selling method ([BR-ORD-026](../rules/br-ord-026-quantity-measure-match.md)), populated [delivery address](../concepts/delivery-address.md) fields ([BR-ORD-022](../rules/br-ord-022-delivery-address-completeness.md)), optional `delivery note` form when supplied ([BR-ORD-027](../rules/br-ord-027-delivery-note-form.md)), and placement strictly prior to derived cut-off ([BR-ORD-007](../rules/br-ord-007-order-cut-off.md), [BR-ORD-008](../rules/br-ord-008-placement-before-cut-off.md)).
3. Ordering locks each line's [agreed price](../concepts/order-line.md#agreed-price) ([BR-ORD-009](../rules/br-ord-009-agreed-price.md)) and calculates [exact line amounts](../concepts/line-amount.md#exact-line-amount), [estimated merchandise total](../concepts/merchandise-total.md#estimated-merchandise-total), and [estimated line amounts](../concepts/line-amount.md#estimated-line-amount) ([BR-ORD-010](../rules/br-ord-010-exact-line-amount.md), [BR-ORD-011](../rules/br-ord-011-merchandise-total.md), [BR-ORD-012](../rules/br-ord-012-line-amounts.md)).
4. Ordering checks the `15.00` minimum order threshold against the estimated merchandise total ([BR-ORD-013](../rules/br-ord-013-minimum-order-value.md)).
5. Ordering calculates [delivery fee](../concepts/delivery-fee.md) ([BR-ORD-014](../rules/br-ord-014-delivery-fee.md)), [estimated total](../concepts/order-total.md#estimated-total), [maximum merchandise total](../concepts/merchandise-total.md#maximum-merchandise-total), and [maximum total](../concepts/order-total.md#maximum-total) ([BR-SHP-003](../rules/br-shp-003-weight-tolerance.md), [BR-ORD-015](../rules/br-ord-015-maximum-total.md)).
6. Ordering assigns an [order number](../concepts/order-number.md), stores the order in stage `awaiting payment`, and records the request identifier.
7. Ordering returns synchronously to the [customer](../concepts/customer.md) the assigned order number, every line (product code, product name, requested quantity, agreed price, and estimated line amount), delivery fee, estimated total, maximum total, [order cut-off](../concepts/order-cut-off.md), and the `delivery note` when supplied, and announces [Order Placed](../events/ordering.md#order-placed).

# Extensions

- **1a. Repeated request with identical request details.** Ordering returns the previously created order with its original agreed prices and response fields while preserving state ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md)).
- **1b. Request identifier reused with conflicting request details.** Ordering refuses with a request-identifier conflict while preserving state.
- **2a. One or more content rules are violated.** Ordering refuses the request locally and returns the full list of detected violations, each naming the affected line or field, while preserving state.
- **4a. Estimated merchandise total falls below `15.00`.** Ordering refuses the request locally, returning the computed total and the `15.00` threshold, while preserving state.

# Refusal outcomes

| Refusal outcome | Triggering rule | State impact | Output events |
| :---- | :---- | :---- | :---- |
| Request identifier conflict | [BR-GEN-001](../rules/br-gen-001-repeated-requests.md) | Preserved | — |
| Accumulated content validation violations (line or field per violation) | [BR-ORD-002](../rules/br-ord-002-at-least-one-order-line.md) to [BR-ORD-008](../rules/br-ord-008-placement-before-cut-off.md), [BR-ORD-022](../rules/br-ord-022-delivery-address-completeness.md), [BR-ORD-026](../rules/br-ord-026-quantity-measure-match.md), [BR-ORD-027](../rules/br-ord-027-delivery-note-form.md) | Preserved | — |
| Estimated merchandise total below `15.00` minimum (actual total, `15.00`) | [BR-ORD-013](../rules/br-ord-013-minimum-order-value.md) | Preserved | — |

# What happens next

| Trigger event | Consumer | Reaction / Action | Announces |
| :---- | :---- | :---- | :---- |
| [Order Placed](../events/ordering.md#order-placed) | [Billing](../contexts/billing.md) | [BIL-R001](../reactions/billing.md#bil-r001-open-payment): opens payment for customer, maximum total, and cut-off | — |
| [Order Placed](../events/ordering.md#order-placed) | Notifications | Sends awaiting-payment notice ([FR-NTF-001](../requirements/notifications.md)) and retains customer e-mail and cut-off | — |

The synchronous customer response returns independently of [BIL-R001](../reactions/billing.md#bil-r001-open-payment) completion (see [UC-002](uc-002-pay-for-an-order.md) extension 2a).

# Rules applied

[BR-ORD-002](../rules/br-ord-002-at-least-one-order-line.md) · [BR-ORD-003](../rules/br-ord-003-one-line-per-product.md) · [BR-ORD-004](../rules/br-ord-004-products-on-offer.md) · [BR-ORD-005](../rules/br-ord-005-requested-weight.md) · [BR-ORD-006](../rules/br-ord-006-requested-piece-count.md) · [BR-ORD-007](../rules/br-ord-007-order-cut-off.md) · [BR-ORD-008](../rules/br-ord-008-placement-before-cut-off.md) · [BR-ORD-009](../rules/br-ord-009-agreed-price.md) · [BR-ORD-010](../rules/br-ord-010-exact-line-amount.md) · [BR-ORD-011](../rules/br-ord-011-merchandise-total.md) · [BR-ORD-012](../rules/br-ord-012-line-amounts.md) · [BR-ORD-013](../rules/br-ord-013-minimum-order-value.md) · [BR-ORD-014](../rules/br-ord-014-delivery-fee.md) · [BR-ORD-015](../rules/br-ord-015-maximum-total.md) · [BR-ORD-022](../rules/br-ord-022-delivery-address-completeness.md) · [BR-ORD-026](../rules/br-ord-026-quantity-measure-match.md) · [BR-ORD-027](../rules/br-ord-027-delivery-note-form.md) · [BR-SHP-003](../rules/br-shp-003-weight-tolerance.md) · [BR-GEN-001](../rules/br-gen-001-repeated-requests.md)

# Downstream rules

[BR-BIL-001](../rules/br-bil-001-authorized-amount.md)

# Requirements

[FR-ORD-002](../requirements/ordering.md) · [FR-ORD-003](../requirements/ordering.md) · [FR-ORD-004](../requirements/ordering.md) · [FR-ORD-005](../requirements/ordering.md) · [FR-GEN-001](../requirements/general.md#requesters) · [FR-GEN-003](../requirements/general.md#requesters) · [FR-GEN-010](../requirements/general.md#contexts-and-announcements)

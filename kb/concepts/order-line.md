---
type: Noun Concept
title: "order line"
description: "An order line is a component of an order specifying one product, its requested quantity, its agreed price, and its line amounts."
tags: [ordering, shipping, part, order-content]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: part
x-spec-owner-context: ordering
---

# Definition

A constituent part of an [order](order.md) requesting a [quantity](quantity.md) of one [product](product.md).

# Classification

- Concept kind: `part`
- Owner context: [Ordering](../contexts/ordering.md) ([requested quantity](#requested-quantity) is communicated to [Shipping](../contexts/shipping.md) via [Order Confirmed](../events/ordering.md#order-confirmed))

# Structure

- Belongs exclusively to one [order](order.md) and is identified within that order by [product code](product-code.md) ([BR-ORD-003](../rules/br-ord-003-one-line-per-product.md)).
- Retains an ordinal position within its order used for tie-breaking remainder cent allocation ([BR-ORD-012](../rules/br-ord-012-line-amounts.md)).
- Properties set at placement: [product code](product-code.md), product name, [selling method](product.md#selling-method), [requested quantity](#requested-quantity), [agreed price](#agreed-price), and [estimated line amount](line-amount.md#estimated-line-amount).
- Properties added at finalization: [picked quantity](shipment-line.md#picked-quantity) and [final line amount](line-amount.md#final-line-amount).

## requested quantity

The [quantity](quantity.md) specified by the customer at placement, matching the product's selling method ([BR-ORD-005](../rules/br-ord-005-requested-weight.md), [BR-ORD-006](../rules/br-ord-006-requested-piece-count.md), [BR-ORD-026](../rules/br-ord-026-quantity-measure-match.md)). For a [weighed product](weighed-product.md), the requested weight serves as the target weight bounded above by [weight tolerance](weight-tolerance.md).

## agreed price

The positive [money amount](money-amount.md) per kilogram or per piece locked to this order line at placement ([BR-ORD-009](../rules/br-ord-009-agreed-price.md)). Later changes to [product price](product-price.md) keep the agreed price fixed.

# Stage properties

Order line properties track the parent [order](order.md#stage-properties) lifecycle:

| Line stage | Parent order stages | Complete set of present properties |
| :---- | :---- | :---- |
| Placed | `awaiting payment`, `confirmed`, `cancelled` | [product code](product-code.md), product name, [selling method](product.md#selling-method), ordinal position, [requested quantity](#requested-quantity), [agreed price](#agreed-price), [estimated line amount](line-amount.md#estimated-line-amount) |
| Finalized | `finalized`, `dispatched`, `delivered`, `undelivered` | All placed properties; [picked quantity](shipment-line.md#picked-quantity); [final line amount](line-amount.md#final-line-amount) |

# Verb concepts

- an [order](order.md) *includes* one or more order lines
- an order line *requests* a [quantity](quantity.md) of exactly one [product](product.md)
- a [shipment line](shipment-line.md) *corresponds to* exactly one order line

# Governing rules

[BR-ORD-003](../rules/br-ord-003-one-line-per-product.md) · [BR-ORD-004](../rules/br-ord-004-products-on-offer.md) · [BR-ORD-005](../rules/br-ord-005-requested-weight.md) · [BR-ORD-006](../rules/br-ord-006-requested-piece-count.md) · [BR-ORD-009](../rules/br-ord-009-agreed-price.md) · [BR-ORD-010](../rules/br-ord-010-exact-line-amount.md) · [BR-ORD-012](../rules/br-ord-012-line-amounts.md) · [BR-ORD-021](../rules/br-ord-021-line-refund.md) · [BR-ORD-026](../rules/br-ord-026-quantity-measure-match.md)

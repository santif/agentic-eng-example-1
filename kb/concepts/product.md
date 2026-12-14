---
type: Noun Concept
title: "product"
description: "A product is a sellable kind of good with a permanent product code, permanent selling method, current price, and offer status."
tags: [ordering, shipping, subject, catalogue]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T09:45:00Z" }
x-spec-concept-kind: subject
x-spec-owner-context: ordering
---

# Definition

A sellable kind of good offered by the Shop. A product denotes the catalogue kind ("Conference pears"), distinct from a specific [quantity](quantity.md) picked for an order.

# Classification

- Concept kind: `subject`
- Owner context: [Ordering](../contexts/ordering.md)

# Structure

- Identified permanently by a [product code](product-code.md).
- Properties: product name, [selling method](#selling-method), [product price](product-price.md), and [offer status](#offer-status).

## selling method

Closed static categorization scheme partitioning every product permanently into one category:

- [weighed product](weighed-product.md): quantified by [weight](quantity.md#weight) in grams and priced per kilogram.
- [unit product](unit-product.md): quantified by [piece count](quantity.md#piece-count) and priced per piece.

## offer status

Reversible two-state categorization scheme controlled by a [merchandiser](merchandiser.md):

- `on offer`: eligible for inclusion in newly placed orders ([BR-ORD-004](../rules/br-ord-004-products-on-offer.md)).
- `withdrawn`: restricted to previously placed orders while removed from new order placement.

# Stage properties

Every row lists the complete set of properties present in that status.

| Offer status | Complete set of present properties | Permitted operations |
| :---- | :---- | :---- |
| `on offer` | `product code`, `product name`, `selling method`, `product price`, `offer status` (`on offer`) | Update `product price` ([UC-012](../use-cases/uc-012-set-a-product-price.md)); switch to `withdrawn` or reaffirm `on offer` ([UC-013](../use-cases/uc-013-change-product-offer-status.md)) |
| `withdrawn` | `product code`, `product name`, `selling method`, `product price`, `offer status` (`withdrawn`) | Update `product price` ([UC-012](../use-cases/uc-012-set-a-product-price.md)); switch to `on offer` or reaffirm `withdrawn` ([UC-013](../use-cases/uc-013-change-product-offer-status.md)) |

# Verb concepts

- a [merchandiser](merchandiser.md) *adds* a product
- a product *has* exactly one current [product price](product-price.md)
- an [order line](order-line.md) *requests* a [quantity](quantity.md) of exactly one product

# Governing rules

[BR-ORD-001](../rules/br-ord-001-positive-product-price.md) · [BR-ORD-003](../rules/br-ord-003-one-line-per-product.md) · [BR-ORD-004](../rules/br-ord-004-products-on-offer.md) · [BR-ORD-023](../rules/br-ord-023-product-code-and-name.md) · [BR-ORD-024](../rules/br-ord-024-selling-method-permanence.md) · [BR-ORD-025](../rules/br-ord-025-product-code-catalogue-registry.md) · [BR-ORD-028](../rules/br-ord-028-customer-catalogue-offer-visibility.md) · [BR-ORD-029](../rules/br-ord-029-catalogue-query-filtering-and-sort-order.md)

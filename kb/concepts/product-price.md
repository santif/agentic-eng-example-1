---
type: Noun Concept
title: "product price"
description: "A product price is the current positive money amount listed per kilogram or per piece of a product."
tags: [ordering, measure, catalogue, pricing]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: measure
x-spec-owner-context: ordering
---

# Definition

The strictly positive [money amount](money-amount.md) currently listed by the Shop for one kilogram of a [weighed product](weighed-product.md) or one piece of a [unit product](unit-product.md).

# Classification

- Concept kind: `measure`
- Owner context: [Ordering](../contexts/ordering.md)

# Structure

- Lower bound: at least `1` cent (`0.01`) ([BR-ORD-001](../rules/br-ord-001-positive-product-price.md)).
- Unit depends on [selling method](product.md#selling-method): cents per kilogram (`weighed product`) or cents per piece (`unit product`).
- Property of [product](product.md); a replacement price set by a [merchandiser](merchandiser.md) takes effect immediately for future orders while preserving [agreed prices](order-line.md#agreed-price) on all existing orders ([BR-ORD-009](../rules/br-ord-009-agreed-price.md)).

# Verb concepts

- a [merchandiser](merchandiser.md) *sets* a product price
- a [product](product.md) *has* exactly one current product price

# Governing rules

[BR-ORD-001](../rules/br-ord-001-positive-product-price.md) · [BR-ORD-009](../rules/br-ord-009-agreed-price.md)

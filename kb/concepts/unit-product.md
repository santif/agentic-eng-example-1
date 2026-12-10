---
type: Noun Concept
title: "unit product"
description: "A unit product is a product measured by piece count and priced per piece."
tags: [ordering, shipping, category, catalogue]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: category
x-spec-owner-context: ordering
---

# Definition

A [product](product.md) whose [quantities](quantity.md) are expressed as [piece count](quantity.md#piece-count) and whose [product price](product-price.md) is stated per piece.

# Classification

- Concept kind: `category` (static specialization of [product](product.md) under [selling method](product.md#selling-method))
- Owner context: [Ordering](../contexts/ordering.md)

# Structure

- Permanent category assigned at product creation ([BR-ORD-024](../rules/br-ord-024-selling-method-permanence.md)).
- Requested quantities range from `1` to `50` pieces ([BR-ORD-006](../rules/br-ord-006-requested-piece-count.md)).
- Picked quantities range from `0` up to the requested piece count ([BR-SHP-005](../rules/br-shp-005-picked-piece-count.md)).

# Examples

Olive oil (1 litre bottle) priced at `8.90` per piece: requested `2` pieces, picked `2`, `1`, or `0` pieces.

# Governing rules

[BR-ORD-006](../rules/br-ord-006-requested-piece-count.md) · [BR-ORD-010](../rules/br-ord-010-exact-line-amount.md) · [BR-ORD-024](../rules/br-ord-024-selling-method-permanence.md) · [BR-ORD-026](../rules/br-ord-026-quantity-measure-match.md) · [BR-SHP-005](../rules/br-shp-005-picked-piece-count.md)

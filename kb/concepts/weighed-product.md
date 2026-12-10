---
type: Noun Concept
title: "weighed product"
description: "A weighed product is a product measured by weight in grams and priced per kilogram."
tags: [ordering, shipping, category, catalogue]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: category
x-spec-owner-context: ordering
---

# Definition

A [product](product.md) whose [quantities](quantity.md) are expressed as [weight](quantity.md#weight) in whole grams and whose [product price](product-price.md) is stated per kilogram (1,000 grams).

# Classification

- Concept kind: `category` (static specialization of [product](product.md) under [selling method](product.md#selling-method))
- Owner context: [Ordering](../contexts/ordering.md)

# Structure

- Permanent category assigned at product creation ([BR-ORD-024](../rules/br-ord-024-selling-method-permanence.md)).
- Requested quantities follow 50 g increments from 50 g to 10,000 g ([BR-ORD-005](../rules/br-ord-005-requested-weight.md)).
- Picked quantities lie from `0 g` up to requested weight plus [weight tolerance](weight-tolerance.md) ([BR-SHP-004](../rules/br-shp-004-picked-weight.md)).

# Examples

Conference pears priced at `2.01` per kilogram: requested `500 g`, upper weight limit `550 g`, picked `540 g`.

# Governing rules

[BR-ORD-005](../rules/br-ord-005-requested-weight.md) · [BR-ORD-010](../rules/br-ord-010-exact-line-amount.md) · [BR-ORD-024](../rules/br-ord-024-selling-method-permanence.md) · [BR-ORD-026](../rules/br-ord-026-quantity-measure-match.md) · [BR-SHP-003](../rules/br-shp-003-weight-tolerance.md) · [BR-SHP-004](../rules/br-shp-004-picked-weight.md)

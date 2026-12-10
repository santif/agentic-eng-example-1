---
type: Noun Concept
title: "quantity"
description: "A quantity is an amount of a product expressed either as a weight in grams or as a piece count."
tags: [ordering, shipping, choice]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: choice
x-spec-owner-context: shared
---

# Definition

An amount of a [product](product.md) measured according to its [selling method](product.md#selling-method).

# Classification

- Concept kind: `choice`
- Owner context: `shared` (Ordering enforces requested bounds; Shipping enforces picked bounds)

# Structure

Closed two-case choice matching `selling method`. A quantity plays one of two roles:

- [requested quantity](order-line.md#requested-quantity): strictly positive bounds enforced at placement ([BR-ORD-005](../rules/br-ord-005-requested-weight.md), [BR-ORD-006](../rules/br-ord-006-requested-piece-count.md), [BR-ORD-026](../rules/br-ord-026-quantity-measure-match.md)).
- [picked quantity](shipment-line.md#picked-quantity): bounds starting at `0` enforced during picking ([BR-SHP-004](../rules/br-shp-004-picked-weight.md), [BR-SHP-005](../rules/br-shp-005-picked-piece-count.md)).

## weight

An integer mass in whole grams (`0 g` or greater) applied exclusively to a [weighed product](weighed-product.md).

## piece count

An integer count of pieces (`0` or greater) applied exclusively to a [unit product](unit-product.md).

# Governing rules

[BR-ORD-005](../rules/br-ord-005-requested-weight.md) · [BR-ORD-006](../rules/br-ord-006-requested-piece-count.md) · [BR-ORD-026](../rules/br-ord-026-quantity-measure-match.md) · [BR-SHP-004](../rules/br-shp-004-picked-weight.md) · [BR-SHP-005](../rules/br-shp-005-picked-piece-count.md)

---
type: Noun Concept
title: "merchandiser"
description: "A merchandiser is a staff member who adds products, sets product prices, and changes product offer status."
tags: [ordering, role, catalogue]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T09:45:00Z" }
x-spec-concept-kind: role
x-spec-owner-context: ordering
---

# Definition

A member of Shop staff who adds [products](product.md), sets [product prices](product-price.md), and manages product [offer status](product.md#offer-status).

# Classification

- Concept kind: `role`
- Owner context: [Ordering](../contexts/ordering.md)

# Structure

- Identified prior to request processing ([FR-GEN-001](../requirements/general.md#requesters)).

# Verb concepts

- a merchandiser *lists* [products](product.md) across `on offer` and `withdrawn` statuses
- a merchandiser *adds* a [product](product.md) to the catalogue
- a merchandiser *sets* the [product price](product-price.md) of a product
- a merchandiser *withdraws* a product from offer or *returns* it to offer

# Governing rules

[BR-ORD-001](../rules/br-ord-001-positive-product-price.md) · [BR-ORD-023](../rules/br-ord-023-product-code-and-name.md) · [BR-ORD-024](../rules/br-ord-024-selling-method-permanence.md) · [BR-ORD-025](../rules/br-ord-025-product-code-catalogue-registry.md) · [BR-ORD-029](../rules/br-ord-029-catalogue-query-filtering-and-sort-order.md)

---
type: Noun Concept
title: "money amount"
description: "A money amount is a currency value in whole cents, zero or greater."
tags: [ordering, billing, measure, pricing]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: measure
x-spec-owner-context: shared
---

# Definition

A monetary value in the Shop's single currency, expressed as an integer count of whole cents (`0` cents or greater).

# Classification

- Concept kind: `measure`
- Owner context: `shared` (Ordering computes order amounts; Billing executes payment amounts)

# Structure

- Unit: whole cents (`1.00` represents 100 cents; `4.90` represents 490 cents).
- Lower bound: `0` cents (`0.00`).
- Fractional-cent values exist exclusively as intermediate rational quantities—each line's [exact line amount](line-amount.md#exact-line-amount) and their intermediate rational sum—prior to rounding to a whole-cent [merchandise total](merchandise-total.md) ([BR-ORD-010](../rules/br-ord-010-exact-line-amount.md), [BR-ORD-011](../rules/br-ord-011-merchandise-total.md)).

# Governing rules

[BR-ORD-001](../rules/br-ord-001-positive-product-price.md) · [BR-ORD-011](../rules/br-ord-011-merchandise-total.md) · [BR-ORD-012](../rules/br-ord-012-line-amounts.md)

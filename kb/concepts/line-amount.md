---
type: Noun Concept
title: "line amount"
description: "A line amount is an exact rational intermediate value or an allocated whole-cent money amount computed for one order line."
tags: [ordering, measure, pricing]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: measure
x-spec-owner-context: ordering
---

# Definition

A monetary figure computed for one [order line](order-line.md) from its [agreed price](order-line.md#agreed-price) and a line [quantity](quantity.md).

# Classification

- Concept kind: `measure` (stage-bound measure family separating exact rational intermediate amounts from allocated whole-cent [money amounts](money-amount.md))
- Owner context: [Ordering](../contexts/ordering.md)

# Structure

Three distinct line measures serve specific pricing stages; `exact line amount` is a rational intermediate value strictly internal to pricing calculation, whereas `estimated line amount` and `final line amount` are whole-cent [money amounts](money-amount.md):

## exact line amount

The exact rational product (in fractional cents, distinct from whole-cent [money amount](money-amount.md)) of a line's [agreed price](order-line.md#agreed-price) and a [quantity](quantity.md) ([BR-ORD-010](../rules/br-ord-010-exact-line-amount.md)). Summed across lines as an exact rational intermediate total prior to half-up rounding ([BR-ORD-011](../rules/br-ord-011-merchandise-total.md)), and used solely inside pricing summation and cent allocation.

## estimated line amount

The allocated whole-cent [money amount](money-amount.md) assigned to an order line at placement from its [requested quantity](order-line.md#requested-quantity) so all estimated line amounts sum to the [estimated merchandise total](merchandise-total.md#estimated-merchandise-total) ([BR-ORD-012](../rules/br-ord-012-line-amounts.md)).

## final line amount

The allocated whole-cent [money amount](money-amount.md) assigned to an order line at finalization from its [picked quantity](shipment-line.md#picked-quantity) so all final line amounts sum to the [final merchandise total](merchandise-total.md#final-merchandise-total) ([BR-ORD-012](../rules/br-ord-012-line-amounts.md)). Equals `0.00` when picked quantity equals `0`.

# Examples

`500 g` at `2.01` per kg yields an exact line amount of `100.5` cents; its allocated estimated line amount is `1.01` or `1.00` according to remainder distribution across the order's lines.

# Governing rules

[BR-ORD-010](../rules/br-ord-010-exact-line-amount.md) · [BR-ORD-012](../rules/br-ord-012-line-amounts.md)

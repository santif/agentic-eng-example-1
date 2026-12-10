---
type: Noun Concept
title: "shipment line"
description: "A shipment line is a component of a shipment corresponding to one order line and recording its picked quantity."
tags: [shipping, ordering, part, picking]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: part
x-spec-owner-context: shipping
---

# Definition

A constituent part of a [shipment](shipment.md) corresponding one-to-one with an [order line](order-line.md) of the confirmed order.

# Classification

- Concept kind: `part`
- Owner context: [Shipping](../contexts/shipping.md) ([picked quantity](#picked-quantity) is communicated to [Ordering](../contexts/ordering.md) via [Shipment Picked](../events/shipping.md#shipment-picked))

# Structure

- Belongs exclusively to one [shipment](shipment.md) and is identified within it by [product code](product-code.md).
- Properties copied from [Order Confirmed](../events/ordering.md#order-confirmed): [product code](product-code.md), product name, [selling method](product.md#selling-method), and [requested quantity](order-line.md#requested-quantity).
- Property added upon picking: [picked quantity](#picked-quantity).

## picked quantity

The [quantity](quantity.md) placed in the shipment as measured by the [picker](picker.md), matching the line's selling method. A value of `0` records stock depletion for that product.

# Stage properties

Shipment line properties track the parent [shipment](shipment.md#stage-properties) lifecycle:

| Line stage | Parent shipment stages | Complete set of present properties |
| :---- | :---- | :---- |
| Awaiting picking | `awaiting picking`, `cancelled` (from `awaiting picking`) | [product code](product-code.md), product name, [selling method](product.md#selling-method), [requested quantity](order-line.md#requested-quantity) |
| Picked | `picked`, `unfulfillable`, `dispatched`, `delivered`, `delivery failed`, `cancelled` (from `picked`) | All awaiting-picking properties; [picked quantity](#picked-quantity) |

# Verb concepts

- a [shipment](shipment.md) *includes* one or more shipment lines
- a shipment line *corresponds to* exactly one [order line](order-line.md)
- a [picking result](picking-result.md) *states* the picked quantity of every shipment line

# Governing rules

[BR-SHP-003](../rules/br-shp-003-weight-tolerance.md) · [BR-SHP-004](../rules/br-shp-004-picked-weight.md) · [BR-SHP-005](../rules/br-shp-005-picked-piece-count.md) · [BR-SHP-006](../rules/br-shp-006-complete-picking-result.md)

---
type: Use Case
title: "UC-005 View the picking list"
description: "Picker retrieves awaiting-picking shipments whose cut-off has passed, sorted by delivery date."
tags: [shipping, query, picking]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T21:47:47Z" }
x-spec-id: UC-005
x-spec-operation-kind: query
x-spec-trigger: actor
x-spec-validation-mode: read-only
---

# Goal

A [picker](../concepts/picker.md) obtains the list of [shipments](../concepts/shipment.md) currently eligible for picking together with each line's picking limits.

# Actors and context

- Primary actor: [picker](../concepts/picker.md)
- Owning context: [Shipping](../contexts/shipping.md)

# Trigger

The [picker](../concepts/picker.md) requests the picking list.

# Required inputs

- Trigger inputs: authenticated [picker](../concepts/picker.md) identifier.
- Reference inputs: current [Shop time](../concepts/order-cut-off.md#shop-time); Shipping's stored [shipments](../concepts/shipment.md) in stage `awaiting picking`.

# Preconditions

The [picker](../concepts/picker.md) is authenticated ([FR-GEN-001](../requirements/general.md#requesters)).

# Main success scenario

1. Shipping selects every [shipment](../concepts/shipment.md) in stage `awaiting picking` satisfying `now >= order cut-off` ([BR-SHP-002](../rules/br-shp-002-picking-after-cut-off.md)), ordered by ascending [delivery date](../concepts/delivery-date.md).
2. For each selected shipment, Shipping returns [order number](../concepts/order-number.md), [delivery date](../concepts/delivery-date.md), optional `delivery note` when present on the shipment, and every [shipment line](../concepts/shipment-line.md) with [product code](../concepts/product-code.md), product name, [selling method](../concepts/product.md#selling-method), [requested quantity](../concepts/order-line.md#requested-quantity), and upper weight limit (`requested weight + weight tolerance`, [BR-SHP-003](../rules/br-shp-003-weight-tolerance.md)) for weighed lines.

# Extensions

- **1a. All stored shipments fall in other stages or prior to cut-off.** Shipping returns an empty list.

# What the view promises

- Domain state stays intact.
- Data originates exclusively from Shipping's physical fulfillment records ([FR-SHP-008](../requirements/shipping.md)).
- A shipment cancelled moments earlier may appear briefly until [SHP-R002](../reactions/shipping.md#shp-r002-cancel-shipment-before-handover) processes [Order Cancelled](../events/ordering.md#order-cancelled); submitting a picking result for a cancelled shipment is refused in [UC-006](uc-006-pick-a-shipment.md).

# Rules applied

[BR-SHP-002](../rules/br-shp-002-picking-after-cut-off.md) · [BR-SHP-003](../rules/br-shp-003-weight-tolerance.md)

# Requirements

[FR-SHP-002](../requirements/shipping.md) · [FR-GEN-001](../requirements/general.md#requesters) · [FR-GEN-003](../requirements/general.md#requesters)

---
type: Noun Concept
title: "picking result"
description: "A picking result is a picker's complete statement of picked quantities for every shipment line of one shipment."
tags: [shipping, composite, picking]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: composite
x-spec-owner-context: shipping
---

# Definition

A [picker](picker.md)'s complete atomic statement recording one [picked quantity](shipment-line.md#picked-quantity) for every [shipment line](shipment-line.md) of one [shipment](shipment.md).

# Classification

- Concept kind: `composite`
- Owner context: [Shipping](../contexts/shipping.md)

# Structure

- One picked quantity entry per [product code](product-code.md) present on the shipment's lines ([BR-SHP-006](../rules/br-shp-006-complete-picking-result.md)).
- Recorded at most once per shipment.
- Classifies the shipment as `picked` when at least one line carries a positive picked quantity, or `unfulfillable` when every line carries `0` ([BR-SHP-007](../rules/br-shp-007-unfulfillable-shipment.md)).

# Verb concepts

- a [picker](picker.md) *states* a picking result for a [shipment](shipment.md)
- a picking result *states* the [picked quantity](shipment-line.md#picked-quantity) of every [shipment line](shipment-line.md)

# Governing rules

[BR-SHP-004](../rules/br-shp-004-picked-weight.md) · [BR-SHP-005](../rules/br-shp-005-picked-piece-count.md) · [BR-SHP-006](../rules/br-shp-006-complete-picking-result.md) · [BR-SHP-007](../rules/br-shp-007-unfulfillable-shipment.md)

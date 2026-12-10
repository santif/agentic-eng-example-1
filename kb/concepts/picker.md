---
type: Noun Concept
title: "picker"
description: "A picker is a staff member who weighs, counts, packs, and records picking results for shipments."
tags: [shipping, role, picking]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: role
x-spec-owner-context: shipping
---

# Definition

A member of Shop staff who gathers [products](product.md) for a [shipment](shipment.md), weighs or counts them, packs them, and records the [picking result](picking-result.md).

# Classification

- Concept kind: `role`
- Owner context: [Shipping](../contexts/shipping.md)

# Structure

- Identified prior to request processing ([FR-GEN-001](../requirements/general.md#requesters)).

# Verb concepts

- a picker *views* the picking list
- a picker *states* a [picking result](picking-result.md) for a [shipment](shipment.md)
- a picker *hands over* a picked shipment to a [carrier](carrier.md)

# Governing rules

[BR-SHP-002](../rules/br-shp-002-picking-after-cut-off.md) · [BR-SHP-006](../rules/br-shp-006-complete-picking-result.md)

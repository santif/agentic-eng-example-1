---
type: Noun Concept
title: "order total"
description: "An order total is the estimated, maximum, or final sum of a merchandise total and the delivery fee."
tags: [ordering, billing, measure, pricing]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: measure
x-spec-owner-context: ordering
---

# Definition

The sum of an [order](order.md)'s [merchandise total](merchandise-total.md) and its [delivery fee](delivery-fee.md).

# Classification

- Concept kind: `measure` (stage-bound measure family)
- Owner context: [Ordering](../contexts/ordering.md) (maximum total and final total are communicated to [Billing](../contexts/billing.md))

# Structure

Three distinct monetary measures calculated at defined lifecycle stages:

## estimated total

[estimated merchandise total](merchandise-total.md#estimated-merchandise-total) plus [delivery fee](delivery-fee.md). Computed at placement; indicates expected customer cost when picked quantities match requested quantities.

## maximum total

[maximum merchandise total](merchandise-total.md#maximum-merchandise-total) plus [delivery fee](delivery-fee.md) ([BR-ORD-015](../rules/br-ord-015-maximum-total.md)). Computed at placement; serves as the upper cost ceiling and the exact [authorized amount](payment.md#authorized-amount) ([BR-BIL-001](../rules/br-bil-001-authorized-amount.md)).

## final total

[final merchandise total](merchandise-total.md#final-merchandise-total) plus [delivery fee](delivery-fee.md) ([BR-ORD-016](../rules/br-ord-016-final-total.md)). Computed at finalization; serves as the exact [captured amount](payment.md#captured-amount) ([BR-BIL-004](../rules/br-bil-004-captured-amount.md)). Satisfies `final total <= maximum total`.

# Examples

In the [worked example](../overview/worked-example.md): estimated total `24.71`, maximum total `24.91`, final total `23.79`.

# Governing rules

[BR-ORD-015](../rules/br-ord-015-maximum-total.md) · [BR-ORD-016](../rules/br-ord-016-final-total.md) · [BR-BIL-001](../rules/br-bil-001-authorized-amount.md) · [BR-BIL-004](../rules/br-bil-004-captured-amount.md)

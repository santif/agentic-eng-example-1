---
type: Noun Concept
title: "refund reference"
description: "A refund reference is the unique identifier naming one granted refund across Ordering and Billing."
tags: [ordering, billing, identifier, refund]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: identifier
x-spec-owner-context: ordering
---

# Definition

The unique identifier assigned by [Ordering](../contexts/ordering.md) to one granted [refund](refund.md) to correlate grant, payout, and repeated-event handling across Ordering and [Billing](../contexts/billing.md).

# Classification

- Concept kind: `identifier`
- Owner context: [Ordering](../contexts/ordering.md) (transmitted to [Billing](../contexts/billing.md) via [Refund Granted](../events/ordering.md#refund-granted) and echoed on [Payment Refunded](../events/billing.md#payment-refunded))

# Structure

- Globally unique across all refunds; used by Billing to guarantee at most one provider refund payout per granted refund ([BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)).

# Examples

`REF-1`

# Governing rules

[BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)

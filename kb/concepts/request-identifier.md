---
type: Noun Concept
title: "request identifier"
description: "A request identifier is a requester-supplied token enabling idempotent handling of repeated requests."
tags: [ordering, billing, shipping, identifier, idempotence]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: identifier
x-spec-owner-context: shared
---

# Definition

A unique token supplied by a requester with a request so the Shop recognizes repeated submissions of the same intention ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md)).

# Classification

- Concept kind: `identifier`
- Owner context: `shared` (enforced independently by Ordering, Billing, and Shipping)

# Structure

- Distinct token chosen by the requester for each new intention and reused exclusively when retrying that exact request; scoped per requester within each context.
- Commands recording a once-assigned shipment fact (dispatch confirmation and delivery outcome report) identify repeated submissions by [order number](order-number.md).

# Examples

`REQ-100`

# Governing rules

[BR-GEN-001](../rules/br-gen-001-repeated-requests.md)

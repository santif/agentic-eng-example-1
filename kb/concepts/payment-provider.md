---
type: Noun Concept
title: "payment provider"
description: "A payment provider is an external company that authorizes, captures, voids, and refunds payments."
tags: [billing, role, payment]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: role
x-spec-owner-context: billing
---

# Definition

An external financial company contracted by the Shop to reserve, capture, release, and refund funds between [customers](customer.md) and the Shop.

# Classification

- Concept kind: `role`
- Owner context: [Billing](../contexts/billing.md)

# Structure

- External counterparty communicating exclusively with [Billing](../contexts/billing.md).
- Issues [payment method](payment-method.md) tokens to customers.
- Replies become final once produced, support status inquiry by instruction identifier, and guarantee single execution per instruction identifier.

# Verb concepts

- a payment provider *authorizes* or *declines* a [payment attempt](payment-attempt.md)
- a payment provider *captures*, *voids*, or *refunds* funds of a [payment](payment.md) upon Billing instruction

# Governing rules

[BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)

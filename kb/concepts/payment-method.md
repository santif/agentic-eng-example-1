---
type: Noun Concept
title: "payment method"
description: "A payment method is a provider-issued payment instrument reference kept private to Billing."
tags: [billing, identifier, payment]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: identifier
x-spec-owner-context: billing
---

# Definition

A provider-issued reference identifying a [customer](customer.md)'s nominated payment instrument for a [payment attempt](payment-attempt.md).

# Classification

- Concept kind: `identifier`
- Owner context: [Billing](../contexts/billing.md)

# Structure

- Supplied by the customer in [UC-002](../use-cases/uc-002-pay-for-an-order.md) and transmitted exclusively to the payment provider.
- Raw card or account details stay inside the [payment provider](payment-provider.md); the payment reference stays private to Billing ([FR-BIL-009](../requirements/billing.md)).

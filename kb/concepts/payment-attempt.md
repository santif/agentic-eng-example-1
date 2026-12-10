---
type: Noun Concept
title: "payment attempt"
description: "A payment attempt is a single authorization try for a payment using a nominated payment method."
tags: [billing, ordering, part, payment, lifecycle]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T12:05:00-03:00" }
x-spec-concept-kind: part
x-spec-owner-context: billing
---

# Definition

A single authorization instruction initiated by a [customer](customer.md) through [Billing](../contexts/billing.md) to the [payment provider](payment-provider.md) using a [payment method](payment-method.md).

# Classification

- Concept kind: `part` (subordinate to [payment](payment.md), carrying its own internal stage lifecycle)
- Owner context: [Billing](../contexts/billing.md) (customer-facing [decline reason](#decline-reason) is communicated to [Ordering](../contexts/ordering.md) via [Payment Declined](../events/billing.md#payment-declined))

# Structure

- Belongs exclusively to one [payment](payment.md).
- **Attempt header** (permanent fields set upon initiation): instruction identifier (used for provider status inquiry and single execution under [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)), [payment method](payment-method.md), requested authorization amount, initiation timestamp, and delivery expiry timestamp `valid_until` (`min(initiated_at + provider_request_ttl, order cut-off)`, see [ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)).

## decline reason

Free-form customer-facing explanation text supplied by the [payment provider](payment-provider.md) when an authorization try settles as `declined` (for example, `"insufficient funds"`). Present exclusively on stage `declined`.

## stage

Forward-only three-stage lifecycle:

| Stage | Meaning |
| :---- | :---- |
| `awaiting reply` | Instruction dispatched to payment provider; final reply pending. |
| `authorized` | Payment provider confirmed reservation of the maximum total (terminal). |
| `declined` | Payment provider declined reservation with a [decline reason](#decline-reason) (terminal). |

# Stage properties

Every row lists the full set of properties present in that stage.

| Stage | Complete set of present properties |
| :---- | :---- |
| `awaiting reply` | Attempt header |
| `authorized` | Attempt header; authorization confirmation timestamp |
| `declined` | Attempt header; [decline reason](#decline-reason); decline timestamp |

# Verb concepts

- a [customer](customer.md) *makes* a payment attempt
- a [payment](payment.md) *is tried by* zero or more payment attempts
- a [payment provider](payment-provider.md) *authorizes* or *declines* a payment attempt

# Governing rules

[BR-BIL-001](../rules/br-bil-001-authorized-amount.md) · [BR-BIL-002](../rules/br-bil-002-payment-attempt-window.md) · [BR-BIL-003](../rules/br-bil-003-lapse-of-unpaid-payments.md) · [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)

---
type: Noun Concept
title: "payment"
description: "A payment is the financial record tracking authorization attempts, capture, voiding, and refund payouts for one order."
tags: [billing, ordering, subject, payment, lifecycle]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T12:36:00-03:00" }
x-spec-concept-kind: subject
x-spec-owner-context: billing
---

# Definition

The financial arrangement through which [Billing](../contexts/billing.md) reserves, captures, releases, and refunds funds for one [order](order.md).

# Classification

- Concept kind: `subject`
- Owner context: [Billing](../contexts/billing.md) (Billing events supply payment facts to [Ordering](../contexts/ordering.md) for customer tracking)

# Structure

- Correlated one-to-one with an order by [order number](order-number.md).
- **Payment header** (permanent fields fixed when Billing creates the payment in [BIL-R001](../reactions/billing.md#bil-r001-open-payment)): [order number](order-number.md), [customer](customer.md) identifier, target authorization amount ([maximum total](order-total.md#maximum-total)), and [order cut-off](order-cut-off.md).
- Whole composed of zero or more [payment attempts](payment-attempt.md).

## authorized amount

The [money amount](money-amount.md) reserved by the [payment provider](payment-provider.md) on the customer's [payment method](payment-method.md), equal to the order's [maximum total](order-total.md#maximum-total) ([BR-BIL-001](../rules/br-bil-001-authorized-amount.md)).

## captured amount

The [money amount](money-amount.md) settled from the authorization, equal to the order's [final total](order-total.md#final-total) ([BR-BIL-004](../rules/br-bil-004-captured-amount.md)).

## released amount

The [money amount](money-amount.md) returned to the customer's available balance when Billing settles or voids an authorization: equals `authorized amount - captured amount` on a `captured` payment ([BR-BIL-004](../rules/br-bil-004-captured-amount.md)) and equals the full [authorized amount](#authorized-amount) on a `voided` payment ([BR-BIL-006](../rules/br-bil-006-payment-of-a-cancelled-order.md)).

## refunded amount

The cumulative sum of all [refunds](refund.md) paid out from a captured payment, bounded above by its [captured amount](#captured-amount) ([BR-BIL-007](../rules/br-bil-007-refund-limit.md)).

## stage

Forward-only categorization scheme partitioning every payment into one stage:

| Stage | Meaning |
| :---- | :---- |
| `open` | Awaiting authorization; customer may initiate attempts strictly prior to cut-off. |
| `authorized` | One attempt succeeded; maximum total is reserved. |
| `capture failed` | Provider permanently refused capture (`CAP-<order>` or `0.00` `VOID-<order>`); automatic retries are halted and escalated to manual staff operations ([ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)). |
| `void failed` | Provider permanently refused void (`VOID-<order>`) following order cancellation; automatic retries are halted and escalated to manual staff operations ([ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)). |
| `captured` | Final total settled and remainder released; eligible for refund payouts (terminal stage). |
| `lapsed` | Cut-off passed with settled declined attempts only (terminal). |
| `closed` | Order cancelled while payment stood `open` (terminal). |
| `voided` | Authorization fully released following order cancellation (terminal). |

`capture failed` and `void failed` are internal operational escalation stages; Billing announces no customer-facing event upon entering them, so [UC-010](../use-cases/uc-010-track-an-order.md) continues displaying payment status `authorized` until staff resolve the escalation and settlement completes.

# Stage properties

Every row lists the full set of properties present in that stage (and sub-stage where active provider reconciliation or cancellation is in progress).

| Stage | Complete set of present properties |
| :---- | :---- |
| `open` (awaiting attempts) | Payment header; ordered list of zero or more settled `declined` [payment attempts](payment-attempt.md) |
| `open` (attempt awaiting reply) | Payment header; zero or more settled `declined` attempts; one active `awaiting reply` attempt with its permanent provider instruction identifier |
| `open` (attempt awaiting reply with pending cancellation) | Payment header; zero or more settled `declined` attempts; one active `awaiting reply` attempt with its permanent provider instruction identifier; pending cancellation record from [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation) |
| `authorized` (awaiting capture) | Payment header; settled attempts comprising one `authorized` attempt and zero or more `declined` attempts; [authorized amount](#authorized-amount) |
| `authorized` (capture in progress) | Payment header; settled attempts comprising one `authorized` attempt and zero or more `declined` attempts; [authorized amount](#authorized-amount); target [final total](order-total.md#final-total) and permanent capture (or full-release) instruction identifier awaiting provider settlement ([BIL-R003](../reactions/billing.md#bil-r003-capture-payment)); set of held [refunds](refund.md) identified by [refund reference](refund-reference.md) ([BIL-R004](../reactions/billing.md#bil-r004-pay-refund)) |
| `capture failed` | Payment header; settled attempts comprising one `authorized` attempt and zero or more `declined` attempts; [authorized amount](#authorized-amount); target [final total](order-total.md#final-total) and failed permanent capture (or `0.00` void) instruction identifier; any held [refunds](refund.md) recorded prior to permanent failure; recorded `provider-instruction-failed` escalation |
| `void failed` | Payment header; settled attempts comprising one `authorized` attempt and zero or more `declined` attempts; [authorized amount](#authorized-amount); failed permanent void instruction identifier (`VOID-<order>`); recorded `provider-instruction-failed` escalation |
| `captured` | Payment header; settled attempts comprising one `authorized` attempt and zero or more `declined` attempts; authorized amount; [captured amount](#captured-amount); [released amount](#released-amount); [refunded amount](#refunded-amount); set of paid [refund references](refund-reference.md); set of pending refund payout instructions (each carrying its [refund reference](refund-reference.md) and amount awaiting provider settlement, strictly disjoint from the paid refund references set); set of permanently failed refund payout instructions (halted and escalated per [ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)) |
| `lapsed` | Payment header; settled `declined` attempts (zero or more) |
| `closed` | Payment header; settled `declined` attempts (zero or more) |
| `voided` | Payment header; settled attempts comprising one `authorized` attempt and zero or more `declined` attempts; [released amount](#released-amount) (equal to prior authorized amount) |

# Verb concepts

- an [order](order.md) *is paid by* exactly one payment
- a payment *is tried by* zero or more [payment attempts](payment-attempt.md)
- a [refund](refund.md) *is paid from* exactly one captured payment

# Governing rules

[BR-BIL-001](../rules/br-bil-001-authorized-amount.md) · [BR-BIL-002](../rules/br-bil-002-payment-attempt-window.md) · [BR-BIL-003](../rules/br-bil-003-lapse-of-unpaid-payments.md) · [BR-BIL-004](../rules/br-bil-004-captured-amount.md) · [BR-BIL-005](../rules/br-bil-005-capture-within-authorization.md) · [BR-BIL-006](../rules/br-bil-006-payment-of-a-cancelled-order.md) · [BR-BIL-007](../rules/br-bil-007-refund-limit.md) · [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)

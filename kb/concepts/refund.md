---
type: Noun Concept
title: "refund"
description: "A refund is an approved positive monetary return for a failed delivery or a delivered order line."
tags: [ordering, billing, subject, refund, lifecycle]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: subject
x-spec-owner-context: ordering
---

# Definition

A strictly positive [money amount](money-amount.md) (at least `0.01`) approved by [Ordering](../contexts/ordering.md) for return to a [customer](customer.md) on a `delivered` or `undelivered` [order](order.md), settled financially by [Billing](../contexts/billing.md) once the order's [payment](payment.md) reaches stage `captured`.

# Classification

- Concept kind: `subject`
- Owner context: [Ordering](../contexts/ordering.md) (grant decision and refund lifecycle; Billing executes payout using the borrowed [refund reference](refund-reference.md) and amount from [Refund Granted](../events/ordering.md#refund-granted))

# Structure

- Identified uniquely by a [refund reference](refund-reference.md).
- Belongs to exactly one [order](order.md) and is paid from that order's captured [payment](payment.md).
- Closed two-case classification by cause:
  - `delivery refund`: equals the order's positive [final total](order-total.md#final-total), granted automatically upon failed delivery caused by `parcel lost` or `parcel damaged` ([BR-ORD-020](../rules/br-ord-020-refund-on-failed-delivery.md)).
  - `line refund`: equals one line's positive [final line amount](line-amount.md#final-line-amount), carrying its [product code](product-code.md) and [refund reason](#refund-reason), granted upon eligible customer request ([BR-ORD-021](../rules/br-ord-021-line-refund.md)).

## refund reason

Closed three-case classification supplied by a customer when requesting a line refund: `damaged`, `poor quality`, or `wrong product`. Recorded for audit under uniform eligibility rules.

## stage

Forward-only two-stage lifecycle:

| Stage | Meaning |
| :---- | :---- |
| `granted` | Approved by Ordering; payout pending execution or capture settlement in Billing. |
| `paid` | Payout recorded by [ORD-R009](../reactions/ordering.md#ord-r009-record-refund-payout) upon receiving [Payment Refunded](../events/billing.md#payment-refunded) (terminal). |

# Stage properties

Every row lists the full set of properties present in that stage.

| Stage | Complete set of present properties |
| :---- | :---- |
| `granted` | [refund reference](refund-reference.md); [order number](order-number.md); positive refund [money amount](money-amount.md); cause (`delivery refund`, or `line refund` with [product code](product-code.md) and [refund reason](#refund-reason)); granted timestamp |
| `paid` | All `granted` properties; payout timestamp |

# Verb concepts

- an [order](order.md) *gives rise to* zero or more refunds
- a [customer](customer.md) *requests* a line refund
- a refund *is paid from* exactly one captured [payment](payment.md)

# Governing rules

[BR-ORD-020](../rules/br-ord-020-refund-on-failed-delivery.md) · [BR-ORD-021](../rules/br-ord-021-line-refund.md) · [BR-BIL-007](../rules/br-bil-007-refund-limit.md) · [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)

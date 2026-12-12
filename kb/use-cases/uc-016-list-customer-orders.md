---
type: Use Case
title: "UC-016 List customer orders"
description: "Customer lists summaries of their own orders with optional order-number search, stage filter, deterministic sorting, and cursor pagination."
tags: [ordering, query, lifecycle]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T10:00:00Z" }
x-spec-id: UC-016
x-spec-operation-kind: query
x-spec-trigger: actor
x-spec-validation-mode: read-only
---

# Goal

A [customer](../concepts/customer.md) retrieves a filtered, deterministically sorted, cursor-paginated list of summary records for [orders](../concepts/order.md) placed by that customer.

# Actors and context

- Primary actor: [customer](../concepts/customer.md)
- Owning context: [Ordering](../contexts/ordering.md)

# Trigger

The [customer](../concepts/customer.md) requests a page of their orders.

# Required inputs

- Trigger inputs: authenticated [customer](../concepts/customer.md) identifier; optional search text on [order number](../concepts/order-number.md); optional [stage](../concepts/order.md#stage) filter (`awaiting payment`, `confirmed`, `finalized`, `dispatched`, `delivered`, `undelivered`, or `cancelled`); optional sort order (descending placement timestamp [default] or ascending delivery date); optional page size (`1` through `100`, defaulting to `20`); optional continuation cursor.
- Reference inputs: current [Shop time](../concepts/order-cut-off.md#shop-time); Ordering's stored [order](../concepts/order.md) and tracking view records belonging to the authenticated customer.

# Preconditions

The [customer](../concepts/customer.md) is authenticated ([FR-GEN-001](../requirements/general.md#requesters)).

# Main success scenario

1. Ordering validates the requested page size ([BR-GEN-003](../rules/br-gen-003-list-page-size-bounds.md)), stage filter and sort order ([BR-ORD-030](../rules/br-ord-030-customer-order-list-filtering-and-sort-order.md)), and any supplied continuation cursor against the active query, filter criteria, and sort order ([BR-GEN-004](../rules/br-gen-004-list-cursor-continuation.md)).
2. Ordering selects stored [orders](../concepts/order.md) whose customer identifier matches the authenticated [customer](../concepts/customer.md) ([BR-GEN-002](../rules/br-gen-002-own-orders-only.md)), narrows by optional case-insensitive search text on [order number](../concepts/order-number.md) and optional stage filter, orders matching entries by the selected sort order with descending lexicographical order number tie-breaking ([BR-ORD-030](../rules/br-ord-030-customer-order-list-filtering-and-sort-order.md)), advances strictly past any supplied continuation cursor boundary key, and slices up to the effective page size.
3. Ordering returns the page of order summaries together with a next-page continuation cursor (present exclusively when further matching customer orders follow the returned slice):

| Section | Fields returned | Source |
| :---- | :---- | :---- |
| Order summary | [order number](../concepts/order-number.md), [stage](../concepts/order.md#stage), placement timestamp, scheduled [delivery date](../concepts/delivery-date.md), [order cut-off](../concepts/order-cut-off.md), number of [order lines](../concepts/order-line.md), cancellation eligibility (current Shop time strictly precedes order cut-off and stage is `awaiting payment` or `confirmed`) | Ordering |
| Summary totals | [delivery fee](../concepts/delivery-fee.md), [estimated total](../concepts/order-total.md#estimated-total), [maximum total](../concepts/order-total.md#maximum-total); once finalized, [final total](../concepts/order-total.md#final-total) | Ordering |
| Payment summary | Displayed payment status from the closed five-case set (`open`, `authorized`, `captured`, `voided`, or `closed at 0.00`, identical to [UC-010](uc-010-track-an-order.md)) | [ORD-R001](../reactions/ordering.md#ord-r001-confirm-order), [ORD-R002](../reactions/ordering.md#ord-r002-cancel-lapsed-payment-order), [ORD-R008](../reactions/ordering.md#ord-r008-record-billing-fact) |
| Page continuation | Next-page continuation cursor when additional matching customer orders remain; omitted/empty otherwise | Ordering |

# Extensions

- **2a. The authenticated customer has zero matching orders or none remain after the supplied continuation cursor.** Ordering returns an empty order list with no next-page continuation cursor.
- **1a. Page size, stage filter, sort order, or continuation cursor violates query constraints.** Ordering refuses the query while preserving domain state.

# Refusal outcomes

| Refusal outcome | Triggering rule | State impact | Output events |
| :---- | :---- | :---- | :---- |
| Page size out of bounds (outside `1` through `100`) | [BR-GEN-003](../rules/br-gen-003-list-page-size-bounds.md) | Read-only | — |
| Unrecognized order stage filter or sort order | [BR-ORD-030](../rules/br-ord-030-customer-order-list-filtering-and-sort-order.md) | Read-only | — |
| Malformed or filter/sort-mismatched continuation cursor | [BR-GEN-004](../rules/br-gen-004-list-cursor-continuation.md) | Read-only | — |

# What the view promises

- Domain state stays intact.
- Orders belonging to other customers are never returned or counted ([BR-GEN-002](../rules/br-gen-002-own-orders-only.md)), even when search text matches another customer's order number.
- Summary totals, displayed payment status, and cancellation eligibility remain coherent with the detail tracking view in [UC-010](uc-010-track-an-order.md).

# Rules applied

[BR-GEN-002](../rules/br-gen-002-own-orders-only.md) · [BR-ORD-030](../rules/br-ord-030-customer-order-list-filtering-and-sort-order.md) · [BR-GEN-003](../rules/br-gen-003-list-page-size-bounds.md) · [BR-GEN-004](../rules/br-gen-004-list-cursor-continuation.md)

# Requirements

[FR-ORD-015](../requirements/ordering.md) · [FR-GEN-001](../requirements/general.md#requesters) · [FR-GEN-002](../requirements/general.md#requesters) · [FR-GEN-003](../requirements/general.md#requesters) · [FR-GEN-015](../requirements/general.md#requesters)

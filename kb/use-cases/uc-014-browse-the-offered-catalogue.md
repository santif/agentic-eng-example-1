---
type: Use Case
title: "UC-014 Browse the offered catalogue"
description: "Customer browses on-offer catalogue products with optional text search, selling-method filter, deterministic sorting, and cursor pagination."
tags: [ordering, query, catalogue]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T10:00:00Z" }
x-spec-id: UC-014
x-spec-operation-kind: query
x-spec-trigger: actor
x-spec-validation-mode: read-only
---

# Goal

A [customer](../concepts/customer.md) browses a filtered, deterministically sorted, cursor-paginated slice of [products](../concepts/product.md) currently `on offer` in the Shop catalogue.

# Actors and context

- Primary actor: [customer](../concepts/customer.md)
- Owning context: [Ordering](../contexts/ordering.md)

# Trigger

The [customer](../concepts/customer.md) requests a page of the offered catalogue.

# Required inputs

- Trigger inputs: authenticated [customer](../concepts/customer.md) identifier; optional search text; optional [selling method](../concepts/product.md#selling-method) filter (`weighed` or `unit`); optional sort order (ascending product name [default], ascending lexicographical product code, ascending product price, or descending product price); optional page size (`1` through `100`, defaulting to `20`); optional continuation cursor.
- Reference inputs: Ordering's stored [products](../concepts/product.md) currently in [offer status](../concepts/product.md#offer-status) `on offer`.

# Preconditions

The [customer](../concepts/customer.md) is authenticated ([FR-GEN-001](../requirements/general.md#requesters)).

# Main success scenario

1. Ordering validates the requested page size ([BR-GEN-003](../rules/br-gen-003-list-page-size-bounds.md)), selling-method filter and sort order ([BR-ORD-029](../rules/br-ord-029-catalogue-query-filtering-and-sort-order.md)), and any supplied continuation cursor against the active query, filter criteria, and sort order ([BR-GEN-004](../rules/br-gen-004-list-cursor-continuation.md)).
2. Ordering selects stored [products](../concepts/product.md) whose current [offer status](../concepts/product.md#offer-status) is `on offer` ([BR-ORD-028](../rules/br-ord-028-customer-catalogue-offer-visibility.md)), narrows by optional case-insensitive search text across product name and [product code](../concepts/product-code.md) and optional selling-method filter ([BR-ORD-029](../rules/br-ord-029-catalogue-query-filtering-and-sort-order.md)), orders matching entries by the selected sort order with ascending lexicographical product code tie-breaking, advances strictly past any supplied continuation cursor boundary key, and slices up to the effective page size.
3. Ordering returns the page of offered products together with a next-page continuation cursor (present exclusively when further matching `on offer` products follow the returned slice):

| Section | Fields returned | Source |
| :---- | :---- | :---- |
| Offered product entry | [product code](../concepts/product-code.md), product name, permanent [selling method](../concepts/product.md#selling-method) (`weighed` or `unit`), current positive [product price](../concepts/product-price.md) (per kilogram for `weighed`, per piece for `unit`) | Ordering |
| Page continuation | Next-page continuation cursor when additional matching `on offer` products remain; omitted/empty otherwise | Ordering |

# Extensions

- **2a. Zero `on offer` products match the active filter or remain after the supplied continuation cursor.** Ordering returns an empty product list with no next-page continuation cursor.
- **1a. Page size, filter, sort order, or continuation cursor violates query constraints.** Ordering refuses the query while preserving domain state.

# Refusal outcomes

| Refusal outcome | Triggering rule | State impact | Output events |
| :---- | :---- | :---- | :---- |
| Page size out of bounds (outside `1` through `100`) | [BR-GEN-003](../rules/br-gen-003-list-page-size-bounds.md) | Read-only | — |
| Unrecognized selling-method filter or sort order | [BR-ORD-029](../rules/br-ord-029-catalogue-query-filtering-and-sort-order.md) | Read-only | — |
| Malformed or filter/sort-mismatched continuation cursor | [BR-GEN-004](../rules/br-gen-004-list-cursor-continuation.md) | Read-only | — |

# What the view promises

- Domain state stays intact.
- `withdrawn` products never appear in the customer catalogue response regardless of search text or selling-method filter ([BR-ORD-028](../rules/br-ord-028-customer-catalogue-offer-visibility.md)).
- Sequential pages fetched using the next-page continuation cursor under unchanged filters and sort order traverse matching `on offer` products in deterministic order without duplicate items across a stable catalogue snapshot.

# Rules applied

[BR-ORD-028](../rules/br-ord-028-customer-catalogue-offer-visibility.md) · [BR-ORD-029](../rules/br-ord-029-catalogue-query-filtering-and-sort-order.md) · [BR-GEN-003](../rules/br-gen-003-list-page-size-bounds.md) · [BR-GEN-004](../rules/br-gen-004-list-cursor-continuation.md)

# Requirements

[FR-ORD-013](../requirements/ordering.md) · [FR-GEN-001](../requirements/general.md#requesters) · [FR-GEN-003](../requirements/general.md#requesters) · [FR-GEN-015](../requirements/general.md#requesters)

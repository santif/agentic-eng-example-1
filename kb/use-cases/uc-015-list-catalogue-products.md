---
type: Use Case
title: "UC-015 List catalogue products"
description: "Merchandiser lists full-catalogue products across on-offer and withdrawn statuses with optional search, filters, deterministic sorting, and cursor pagination."
tags: [ordering, query, catalogue]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T10:00:00Z" }
x-spec-id: UC-015
x-spec-operation-kind: query
x-spec-trigger: actor
x-spec-validation-mode: read-only
---

# Goal

A [merchandiser](../concepts/merchandiser.md) inspects a filtered, deterministically sorted, cursor-paginated slice of the full [product](../concepts/product.md) catalogue across both `on offer` and `withdrawn` statuses.

# Actors and context

- Primary actor: [merchandiser](../concepts/merchandiser.md)
- Owning context: [Ordering](../contexts/ordering.md)

# Trigger

The [merchandiser](../concepts/merchandiser.md) requests a page of catalogue products.

# Required inputs

- Trigger inputs: authenticated [merchandiser](../concepts/merchandiser.md) identifier; optional search text; optional [offer status](../concepts/product.md#offer-status) filter (`on offer` or `withdrawn`); optional [selling method](../concepts/product.md#selling-method) filter (`weighed` or `unit`); optional sort order (ascending product name [default], ascending lexicographical product code, ascending product price, or descending product price); optional page size (`1` through `100`, defaulting to `20`); optional continuation cursor.
- Reference inputs: Ordering's complete stored [product](../concepts/product.md) catalogue.

# Preconditions

The [merchandiser](../concepts/merchandiser.md) is authenticated ([FR-GEN-001](../requirements/general.md#requesters)).

# Main success scenario

1. Ordering validates the requested page size ([BR-GEN-003](../rules/br-gen-003-list-page-size-bounds.md)), offer-status filter, selling-method filter, and sort order ([BR-ORD-029](../rules/br-ord-029-catalogue-query-filtering-and-sort-order.md)), and any supplied continuation cursor against the active query, filter criteria, and sort order ([BR-GEN-004](../rules/br-gen-004-list-cursor-continuation.md)).
2. Ordering selects stored [products](../concepts/product.md) across `on offer` and `withdrawn`, narrows by optional case-insensitive search text across [product code](../concepts/product-code.md) and product name, optional offer-status filter, and optional selling-method filter, orders matching entries by the selected sort order with ascending lexicographical product code tie-breaking ([BR-ORD-029](../rules/br-ord-029-catalogue-query-filtering-and-sort-order.md)), advances strictly past any supplied continuation cursor boundary key, and slices up to the effective page size.
3. Ordering returns the page of catalogue products together with a next-page continuation cursor (present exclusively when further matching products follow the returned slice):

| Section | Fields returned | Source |
| :---- | :---- | :---- |
| Catalogue product entry | [product code](../concepts/product-code.md), product name, permanent [selling method](../concepts/product.md#selling-method) (`weighed` or `unit`), current positive [product price](../concepts/product-price.md), current [offer status](../concepts/product.md#offer-status) (`on offer` or `withdrawn`) | Ordering |
| Page continuation | Next-page continuation cursor when additional matching products remain; omitted/empty otherwise | Ordering |

# Extensions

- **2a. Zero catalogue products match the active filters or remain after the supplied continuation cursor.** Ordering returns an empty product list with no next-page continuation cursor.
- **1a. Page size, filter, sort order, or continuation cursor violates query constraints.** Ordering refuses the query while preserving domain state.

# Refusal outcomes

| Refusal outcome | Triggering rule | State impact | Output events |
| :---- | :---- | :---- | :---- |
| Page size out of bounds (outside `1` through `100`) | [BR-GEN-003](../rules/br-gen-003-list-page-size-bounds.md) | Read-only | — |
| Unrecognized offer-status filter, selling-method filter, or sort order | [BR-ORD-029](../rules/br-ord-029-catalogue-query-filtering-and-sort-order.md) | Read-only | — |
| Malformed or filter/sort-mismatched continuation cursor | [BR-GEN-004](../rules/br-gen-004-list-cursor-continuation.md) | Read-only | — |

# What the view promises

- Domain state stays intact.
- Both `on offer` and `withdrawn` products remain inspectable by merchandisers so withdrawn items can be repriced ([UC-012](uc-012-set-a-product-price.md)) or returned to offer ([UC-013](uc-013-change-product-offer-status.md)).

# Rules applied

[BR-ORD-029](../rules/br-ord-029-catalogue-query-filtering-and-sort-order.md) · [BR-GEN-003](../rules/br-gen-003-list-page-size-bounds.md) · [BR-GEN-004](../rules/br-gen-004-list-cursor-continuation.md)

# Requirements

[FR-ORD-014](../requirements/ordering.md) · [FR-GEN-001](../requirements/general.md#requesters) · [FR-GEN-003](../requirements/general.md#requesters) · [FR-GEN-015](../requirements/general.md#requesters)

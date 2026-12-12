---
type: Use Case
title: "UC-017 List carrier shipments"
description: "Carrier lists picked shipments available for collection and post-dispatch shipments assigned to that carrier with optional search, filters, deterministic sorting, and cursor pagination."
tags: [shipping, query, dispatch, delivery]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T10:00:00Z" }
x-spec-id: UC-017
x-spec-operation-kind: query
x-spec-trigger: actor
x-spec-validation-mode: read-only
---

# Goal

A [carrier](../concepts/carrier.md) retrieves a filtered, deterministically sorted, cursor-paginated list of [shipments](../concepts/shipment.md) currently ready for parcel collection (`picked`) or previously dispatched by that same carrier (`dispatched`, `delivered`, `delivery failed`).

# Actors and context

- Primary actor: [carrier](../concepts/carrier.md)
- Owning context: [Shipping](../contexts/shipping.md)

# Trigger

The [carrier](../concepts/carrier.md) requests a page of carrier-eligible shipments.

# Required inputs

- Trigger inputs: authenticated [carrier](../concepts/carrier.md) identifier; optional search text across [order number](../concepts/order-number.md), [tracking number](../concepts/tracking-number.md), and postcode; optional shipment [stage](../concepts/shipment.md#stage) filter (`picked`, `dispatched`, `delivered`, or `delivery failed`); optional [delivery date](../concepts/delivery-date.md) filter (`YYYY-MM-DD`); optional sort order (ascending delivery date [default] or ascending lexicographical order number); optional page size (`1` through `100`, defaulting to `20`); optional continuation cursor.
- Reference inputs: Shipping's stored [shipments](../concepts/shipment.md).

# Preconditions

The [carrier](../concepts/carrier.md) is authenticated ([FR-GEN-001](../requirements/general.md#requesters)).

# Main success scenario

1. Shipping validates the requested page size ([BR-GEN-003](../rules/br-gen-003-list-page-size-bounds.md)), stage filter, delivery-date filter, and sort order ([BR-SHP-017](../rules/br-shp-017-carrier-shipment-list-filtering-and-sort-order.md)), and any supplied continuation cursor against the active query, filter criteria, and sort order ([BR-GEN-004](../rules/br-gen-004-list-cursor-continuation.md)).
2. Shipping selects stored [shipments](../concepts/shipment.md) satisfying carrier visibility ([BR-SHP-016](../rules/br-shp-016-carrier-shipment-list-visibility.md): stage `picked`, or stage in `dispatched`, `delivered`, `delivery failed` whose recorded dispatching carrier equals the authenticated carrier), narrows by optional case-insensitive search text across [order number](../concepts/order-number.md), [tracking number](../concepts/tracking-number.md), and postcode, optional stage filter, and optional delivery-date filter, orders matching entries by the selected sort order ([BR-SHP-017](../rules/br-shp-017-carrier-shipment-list-filtering-and-sort-order.md)), advances strictly past any supplied continuation cursor boundary key, and slices up to the effective page size.
3. Shipping returns the page of shipment summaries together with a next-page continuation cursor (present exclusively when further matching carrier-visible shipments follow the returned slice):

| Section | Fields returned | Source |
| :---- | :---- | :---- |
| Shipment summary | Correlating [order number](../concepts/order-number.md), shipment [stage](../concepts/shipment.md#stage) (`picked`, `dispatched`, `delivered`, or `delivery failed`), scheduled [delivery date](../concepts/delivery-date.md), [order cut-off](../concepts/order-cut-off.md), [delivery address](../concepts/delivery-address.md) (recipient name, street and number, city, postcode), optional `delivery note` when present, number of [shipment lines](../concepts/shipment-line.md) | Shipping |
| Dispatch and delivery metadata | Recorded dispatching [carrier](../concepts/carrier.md) identifier, assigned [tracking number](../concepts/tracking-number.md), and physical handover timestamp (present on `dispatched`, `delivered`, and `delivery failed`); delivery timestamp (present exclusively on `delivered`); recorded [failure reason](../concepts/delivery-outcome.md#failure-reason) (present exclusively on `delivery failed`) | Shipping |
| Page continuation | Next-page continuation cursor when additional matching carrier-visible shipments remain; omitted/empty otherwise | Shipping |

# Extensions

- **2a. Zero carrier-visible shipments match the active filters or remain after the supplied continuation cursor.** Shipping returns an empty shipment list with no next-page continuation cursor.
- **1a. Page size, stage filter, delivery-date filter, sort order, or continuation cursor violates query constraints.** Shipping refuses the query while preserving domain state.

# Refusal outcomes

| Refusal outcome | Triggering rule | State impact | Output events |
| :---- | :---- | :---- | :---- |
| Page size out of bounds (outside `1` through `100`) | [BR-GEN-003](../rules/br-gen-003-list-page-size-bounds.md) | Read-only | — |
| Non-carrier-visible or unknown stage filter, invalid delivery date, or unknown sort order | [BR-SHP-017](../rules/br-shp-017-carrier-shipment-list-filtering-and-sort-order.md) | Read-only | — |
| Malformed or filter/sort-mismatched continuation cursor | [BR-GEN-004](../rules/br-gen-004-list-cursor-continuation.md) | Read-only | — |

# What the view promises

- Domain state stays intact.
- Data originates exclusively from Shipping's physical fulfillment records ([FR-SHP-008](../requirements/shipping.md)).
- Shipments in `awaiting picking`, `unfulfillable`, or `cancelled`, and post-dispatch shipments handled by other carriers, never appear in the response ([BR-SHP-016](../rules/br-shp-016-carrier-shipment-list-visibility.md)).

# Rules applied

[BR-SHP-016](../rules/br-shp-016-carrier-shipment-list-visibility.md) · [BR-SHP-017](../rules/br-shp-017-carrier-shipment-list-filtering-and-sort-order.md) · [BR-GEN-003](../rules/br-gen-003-list-page-size-bounds.md) · [BR-GEN-004](../rules/br-gen-004-list-cursor-continuation.md)

# Requirements

[FR-SHP-009](../requirements/shipping.md) · [FR-SHP-008](../requirements/shipping.md) · [FR-GEN-001](../requirements/general.md#requesters) · [FR-GEN-003](../requirements/general.md#requesters) · [FR-GEN-015](../requirements/general.md#requesters)

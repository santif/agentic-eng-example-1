---
type: Bounded Context
title: "Shipping"
description: "Shipping manages picking readiness, picking validation, dispatch tracking, and delivery outcome reporting."
tags: [shipping, context]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T09:45:00Z" }
---

# Purpose

Shipping owns physical fulfillment from confirmation through delivery outcome: preparing the picking list at or after cut-off, validating [picking results](../concepts/picking-result.md), recording dispatch under unique [tracking numbers](../concepts/tracking-number.md) and physical handover timestamps, and recording carrier [delivery outcomes](../concepts/delivery-outcome.md).

# Owned terms

- Roles: [picker](../concepts/picker.md), [carrier](../concepts/carrier.md)
- Subjects and parts: [shipment](../concepts/shipment.md), [shipment line](../concepts/shipment-line.md)
- Composites: [picking result](../concepts/picking-result.md)
- Choices: [delivery outcome](../concepts/delivery-outcome.md)
- Identifiers: [tracking number](../concepts/tracking-number.md)

# Shared terms

- [quantity](../concepts/quantity.md) and [weight tolerance](../concepts/weight-tolerance.md) (shared units with Ordering)
- [request identifier](../concepts/request-identifier.md) (shared across all contexts)

# Borrowed terms

- From Ordering: [order](../concepts/order.md) (referenced strictly by [order number](../concepts/order-number.md)), [order cut-off](../concepts/order-cut-off.md), [delivery date](../concepts/delivery-date.md), [delivery address](../concepts/delivery-address.md), optional `delivery note`, and per-line [product code](../concepts/product-code.md), product name, [selling method](../concepts/product.md#selling-method) ([weighed product](../concepts/weighed-product.md) or [unit product](../concepts/unit-product.md)), and [requested quantity](../concepts/order-line.md#requested-quantity).

Shipping makes all decisions strictly from physical fulfillment data ([FR-SHP-008](../requirements/shipping.md)).

# Decides alone

- Picking eligibility against shipment stage and cut-off.
- Validity and fulfillability of each picking result.
- Dispatch eligibility, handover timestamp bounds, and context-wide tracking number uniqueness.
- Dispatching carrier authority, delivery timestamp bounds, and recording of the single final delivery outcome per dispatched shipment.

# Handles requests

| Request | Actor | Use case |
| :---- | :---- | :---- |
| State a picking result | [picker](../concepts/picker.md) | [UC-006](../use-cases/uc-006-pick-a-shipment.md) |
| Confirm shipment collection with tracking number and handover timestamp | [carrier](../concepts/carrier.md) | [UC-007](../use-cases/uc-007-dispatch-a-shipment.md) |
| Report a delivery outcome | [carrier](../concepts/carrier.md) | [UC-008](../use-cases/uc-008-report-a-delivery-outcome.md) |

# Reacts to events

Stage matrices reside in [Shipping reactions](../reactions/shipping.md).

| Id | Trigger event | Action | Announces |
| :---- | :---- | :---- | :---- |
| [SHP-R001](../reactions/shipping.md#shp-r001-create-shipment) | [Order Confirmed](../events/ordering.md#order-confirmed) | Creates shipment in `awaiting picking` | — |
| [SHP-R002](../reactions/shipping.md#shp-r002-cancel-shipment-before-handover) | [Order Cancelled](../events/ordering.md#order-cancelled) (Shipping receives solely `order number` and cancellation fact) | Cancels shipment when stage is `awaiting picking` or `picked`; escalates post-handover shipments to manual parcel recovery | — |

# Offers views

| View | Actor | Use case |
| :---- | :---- | :---- |
| Picking list | [picker](../concepts/picker.md) | [UC-005](../use-cases/uc-005-view-the-picking-list.md) |
| Carrier shipment list (`picked` shipments available for collection and post-dispatch shipments assigned to the requesting carrier, with search, filters, deterministic sort, and cursor pagination) | [carrier](../concepts/carrier.md) | [UC-017](../use-cases/uc-017-list-carrier-shipments.md) |

# Announces

[Shipment Picked](../events/shipping.md#shipment-picked) · [Shipment Unfulfillable](../events/shipping.md#shipment-unfulfillable) · [Shipment Dispatched](../events/shipping.md#shipment-dispatched) · [Shipment Delivered](../events/shipping.md#shipment-delivered) · [Delivery Failed](../events/shipping.md#delivery-failed)

# Functional requirements

See [Shipping requirements](../requirements/shipping.md) (`FR-SHP-001` through `FR-SHP-009`).

# External counterparties

Shipping interacts with [carrier](../concepts/carrier.md) systems that transmit collection confirmations and delivery outcomes, potentially with duplicate or delayed delivery.

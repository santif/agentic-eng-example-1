---
type: Event Catalog
title: "Shipping events"
description: "This catalog specifies the five published business events announced by Shipping: Shipment Picked, Shipment Unfulfillable, Shipment Dispatched, Shipment Delivered, and Delivery Failed."
tags: [shipping, event]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
---

# Common envelope

Every business event announced by [Shipping](../contexts/shipping.md) carries exclusively physical fulfillment data ([FR-SHP-008](../requirements/shipping.md)) with:

- Event identifier (unique identifier supporting idempotent consumption, [FR-GEN-008](../requirements/general.md#contexts-and-announcements))
- [order number](../concepts/order-number.md)
- Occurrence timestamp in [Shop time](../concepts/order-cut-off.md#shop-time)

# Events

## Shipment Picked

**Means:** A [picker](../concepts/picker.md) recorded a complete [picking result](../concepts/picking-result.md) with at least one positive [picked quantity](../concepts/shipment-line.md#picked-quantity); the shipment entered stage `picked`.

**Announced in:** [UC-006](../use-cases/uc-006-pick-a-shipment.md)

**Carries:** Ordered list of [shipment lines](../concepts/shipment-line.md), each carrying [product code](../concepts/product-code.md) and [picked quantity](../concepts/shipment-line.md#picked-quantity).

**Heard by:** [Ordering](../contexts/ordering.md) ([ORD-R004](../reactions/ordering.md#ord-r004-finalize-order-total)).

## Shipment Unfulfillable

**Means:** A picker recorded a complete picking result in which every picked quantity equals `0`; the shipment entered terminal stage `unfulfillable`.

**Announced in:** [UC-006](../use-cases/uc-006-pick-a-shipment.md)

**Carries:** Envelope fields only.

**Heard by:** [Ordering](../contexts/ordering.md) ([ORD-R003](../reactions/ordering.md#ord-r003-cancel-unfulfillable-order)).

## Shipment Dispatched

**Means:** A [carrier](../concepts/carrier.md) confirmed physical collection of a picked shipment under a permanent unique [tracking number](../concepts/tracking-number.md); the shipment entered stage `dispatched`.

**Announced in:** [UC-007](../use-cases/uc-007-dispatch-a-shipment.md)

**Carries:** [carrier](../concepts/carrier.md) identifier; [tracking number](../concepts/tracking-number.md); handover timestamp in [Shop time](../concepts/order-cut-off.md#shop-time).

**Heard by:** [Ordering](../contexts/ordering.md) ([ORD-R005](../reactions/ordering.md#ord-r005-record-dispatch)); [Notifications](../contexts/notifications.md) ([NTF-R006](../reactions/notifications.md#ntf-r006-compose-shipment-dispatched-letter), [FR-NTF-006](../requirements/notifications.md)).

## Shipment Delivered

**Means:** The dispatching carrier reported delivery of a dispatched shipment; the shipment entered terminal stage `delivered`.

**Announced in:** [UC-008](../use-cases/uc-008-report-a-delivery-outcome.md)

**Carries:** Delivery timestamp in [Shop time](../concepts/order-cut-off.md#shop-time).

**Heard by:** [Ordering](../contexts/ordering.md) ([ORD-R006](../reactions/ordering.md#ord-r006-record-delivery)); [Notifications](../contexts/notifications.md) ([NTF-R007](../reactions/notifications.md#ntf-r007-compose-shipment-delivered-letter), [FR-NTF-007](../requirements/notifications.md)).

## Delivery Failed

**Means:** The dispatching carrier reported permanent delivery failure for a dispatched shipment; the shipment entered terminal stage `delivery failed`.

**Announced in:** [UC-008](../use-cases/uc-008-report-a-delivery-outcome.md)

**Carries:** [failure reason](../concepts/delivery-outcome.md#failure-reason) (`recipient absent`, `parcel damaged`, or `parcel lost`).

**Heard by:** [Ordering](../contexts/ordering.md) ([ORD-R007](../reactions/ordering.md#ord-r007-record-delivery-failure), which resolves refund entitlement and announces [Order Undelivered](ordering.md#order-undelivered) to Notifications).

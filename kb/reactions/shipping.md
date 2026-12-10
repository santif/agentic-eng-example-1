---
type: Reaction Catalog
title: "Shipping reactions"
description: "This catalog specifies the two asynchronous event reactions owned by Shipping, covering SHP-R001 and SHP-R002."
tags: [shipping, reaction]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T21:47:47Z" }
---

# Overview

Shipping executes two decision reactions (`SHP-R001` and `SHP-R002`). Both handle each distinct event identifier once ([FR-GEN-008](../requirements/general.md#contexts-and-announcements)), receive and apply Ordering events per order number in emission order ([FR-GEN-011](../requirements/general.md#contexts-and-announcements)), and reconcile cancellation races with local picking and dispatch commands ([FR-GEN-009](../requirements/general.md#contexts-and-announcements)).

# Reactions

## SHP-R001 Create shipment

- **Trigger event:** [Order Confirmed](../events/ordering.md#order-confirmed)
- **Target subject:** [shipment](../concepts/shipment.md)
- **Required inputs:** Optional stored shipment record matching [order number](../concepts/order-number.md); [delivery date](../concepts/delivery-date.md), [order cut-off](../concepts/order-cut-off.md), [delivery address](../concepts/delivery-address.md), optional `delivery note` (may be absent on events without a note), and line specifications from event.
- **Stage behavior:**

| Current shipment state | Action | Output events |
| :---- | :---- | :---- |
| Initial | Create shipment in stage `awaiting picking` retaining optional `delivery note` when present, with one [shipment line](../concepts/shipment-line.md) per line in the event. | — |
| Any existing stage (`awaiting picking`, `picked`, `unfulfillable`, `dispatched`, `delivered`, `delivery failed`, `cancelled`) (repeated delivery) | Preserve existing shipment. | — |

- **Rules applied:** [BR-SHP-001](../rules/br-shp-001-one-shipment-per-confirmed-order.md)
- **Requirements:** [FR-SHP-001](../requirements/shipping.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-011](../requirements/general.md#contexts-and-announcements)
- **Idempotence:** Repeated `Order Confirmed` events preserve the single shipment.

## SHP-R002 Cancel shipment before handover

- **Trigger event:** [Order Cancelled](../events/ordering.md#order-cancelled) (Shipping receives solely [order number](../concepts/order-number.md) and the cancellation fact)
- **Target subject:** [shipment](../concepts/shipment.md)
- **Required inputs:** Optional stored shipment record matching [order number](../concepts/order-number.md); current [Shop time](../concepts/order-cut-off.md#shop-time).
- **Stage behavior:**

| Current shipment state | Action | Output events |
| :---- | :---- | :---- |
| `awaiting picking` | Transition shipment to terminal stage `cancelled` (from `awaiting picking`) with cancellation timestamp; remove from picking list eligibility. | — |
| `picked` | Transition shipment to terminal stage `cancelled` (from `picked`) preserving recorded [picking result](../concepts/picking-result.md) and `picking timestamp` with cancellation timestamp, halting [UC-007](../use-cases/uc-007-dispatch-a-shipment.md) dispatch; picker returns packed produce to stock (any delayed `UC-007` confirmation arriving subsequently follows [UC-007](../use-cases/uc-007-dispatch-a-shipment.md) extension 3d). | — |
| Initial (reachable when order cancelled prior to confirmation) | Preserve state (order stopped in Ordering prior to [Order Confirmed](../events/ordering.md#order-confirmed)). | — |
| `unfulfillable`, `cancelled` (repeated delivery / already terminal) | Preserve existing terminal stage. | — |
| `dispatched`, `delivered`, `delivery failed` (post-handover cancellation race) | Preserve existing stage (carrier handover has occurred); escalate to manual parcel recovery while Ordering stays `cancelled` at `0.00` charge. | — |

- **Rules applied:** [BR-SHP-012](../rules/br-shp-012-shipment-of-a-cancelled-order.md)
- **Requirements:** [FR-SHP-007](../requirements/shipping.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-009](../requirements/general.md#contexts-and-announcements), [FR-GEN-011](../requirements/general.md#contexts-and-announcements)
- **Idempotence:** Repeated `Order Cancelled` events preserve terminal stage `cancelled` or the existing post-handover stage.

---
type: Use Case
title: "UC-007 Dispatch a shipment"
description: "Carrier confirms collection of a picked shipment under a unique permanent tracking number and physical handover timestamp."
tags: [shipping, command, dispatch]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T22:36:30Z" }
x-spec-id: UC-007
x-spec-operation-kind: command
x-spec-trigger: actor
x-spec-validation-mode: short-circuit
---

# Goal

A [carrier](../concepts/carrier.md) records physical collection of a `picked` [shipment](../concepts/shipment.md) under a valid, permanent, globally unique [tracking number](../concepts/tracking-number.md) and physical handover timestamp.

# Actors and context

- Primary actor: [carrier](../concepts/carrier.md) (automated system)
- Supporting actor: [picker](../concepts/picker.md) (physical handover)
- Owning context: [Shipping](../contexts/shipping.md)

# Trigger

The [carrier](../concepts/carrier.md) submits a collection confirmation specifying [order number](../concepts/order-number.md), [tracking number](../concepts/tracking-number.md), and physical `handover timestamp` in [Shop time](../concepts/order-cut-off.md#shop-time).

# Required inputs

- Trigger inputs: authenticated [carrier](../concepts/carrier.md) identifier, [order number](../concepts/order-number.md), [tracking number](../concepts/tracking-number.md), physical `handover timestamp` in [Shop time](../concepts/order-cut-off.md#shop-time).
- Reference inputs: current [Shop time](../concepts/order-cut-off.md#shop-time); stored [shipment](../concepts/shipment.md) record (including `picking timestamp`); context-wide record of assigned tracking numbers ([BR-SHP-010](../rules/br-shp-010-tracking-number-permanence.md)).

# Preconditions

The [carrier](../concepts/carrier.md) is authenticated ([FR-GEN-001](../requirements/general.md#requesters)).

# Main success scenario

1. Shipping validates [tracking number](../concepts/tracking-number.md) form ([BR-SHP-009](../rules/br-shp-009-tracking-number-form.md)).
2. Shipping checks repeated-submission idempotence and conflicts on already dispatched, delivered, or delivery-failed [shipments](../concepts/shipment.md) ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md), [BR-SHP-010](../rules/br-shp-010-tracking-number-permanence.md)).
3. For a fresh dispatch, Shipping verifies shipment existence and stage `picked` ([BR-SHP-008](../rules/br-shp-008-dispatch-of-picked-shipments.md)), verifies chronological handover bounds (`picking timestamp <= handover timestamp <= current Shop time`, [BR-SHP-015](../rules/br-shp-015-dispatch-handover-timestamp.md)), and verifies tracking number availability across all shipments ([BR-SHP-010](../rules/br-shp-010-tracking-number-permanence.md)).
4. Shipping records the [carrier](../concepts/carrier.md) identifier, tracking number, physical `handover timestamp`, and `dispatch recording timestamp` (`current Shop time`), binds the tracking number permanently to this shipment, and transitions the shipment to stage `dispatched`.
5. Shipping returns collection confirmation synchronously to the carrier and announces [Shipment Dispatched](../events/shipping.md#shipment-dispatched).

# Extensions

- **1a. Tracking number violates code-point length, control-character, or boundary-visibility rules.** Shipping refuses locally ([BR-SHP-009](../rules/br-shp-009-tracking-number-form.md)).
- **2a. Shipment stands in `dispatched`, `delivered`, or `delivery failed` under the identical carrier, tracking number, and handover timestamp.** Shipping returns original acceptance locally while preserving state ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md)).
- **2b. Shipment stands in `dispatched`, `delivered`, or `delivery failed` under a conflicting tracking number, carrier, or handover timestamp.** Shipping refuses as a dispatch conflict while preserving state ([BR-SHP-010](../rules/br-shp-010-tracking-number-permanence.md)).
- **3a. Tracking number already identifies another shipment.** Shipping refuses while preserving state ([BR-SHP-010](../rules/br-shp-010-tracking-number-permanence.md)).
- **3b. Order number differs from every stored shipment, or shipment stands in `awaiting picking`, `unfulfillable`, or `cancelled` (from `awaiting picking`).** Shipping refuses locally while preserving state ([BR-SHP-008](../rules/br-shp-008-dispatch-of-picked-shipments.md)).
- **3c. Physical `handover timestamp` falls earlier than `picking timestamp` or later than `current Shop time`.** Shipping refuses locally while preserving state ([BR-SHP-015](../rules/br-shp-015-dispatch-handover-timestamp.md)).
- **3d. Shipment stands in `cancelled` (from `picked`) and the delayed confirmation carries a valid tracking number ([BR-SHP-009](../rules/br-shp-009-tracking-number-form.md), [BR-SHP-010](../rules/br-shp-010-tracking-number-permanence.md)) and a physical `handover timestamp` satisfying [BR-SHP-015](../rules/br-shp-015-dispatch-handover-timestamp.md) (`picking timestamp <= handover timestamp <= current Shop time`).** Shipping preserves terminal stage `cancelled`, records the carrier identifier, tracking number, and physical `handover timestamp` in an operational escalation record, escalates to manual parcel recovery (corresponding to post-handover cancellation in [SHP-R002](../reactions/shipping.md#shp-r002-cancel-shipment-before-handover)), and refuses dispatch confirmation locally while preserving Ordering's `cancelled` state and `0.00` customer charge.

# Refusal outcomes

| Refusal outcome | Triggering rule | State impact | Output events |
| :---- | :---- | :---- | :---- |
| Tracking number form violation (length or character boundary) | [BR-SHP-009](../rules/br-shp-009-tracking-number-form.md) | Preserved | — |
| Order number differs from every stored shipment | [BR-SHP-008](../rules/br-shp-008-dispatch-of-picked-shipments.md) | Preserved | — |
| Shipment stage requires `picked` (`awaiting picking`, `unfulfillable`, or `cancelled` from `awaiting picking`) | [BR-SHP-008](../rules/br-shp-008-dispatch-of-picked-shipments.md) | Preserved | — |
| Shipment cancelled from `picked` prior to confirmation (escalated to manual parcel recovery with carrier custody details when `BR-SHP-015` holds) | [BR-SHP-008](../rules/br-shp-008-dispatch-of-picked-shipments.md), [BR-SHP-015](../rules/br-shp-015-dispatch-handover-timestamp.md) | Preserved (`cancelled`); escalation logged | — |
| Physical handover timestamp falls earlier than picking timestamp or later than current Shop time | [BR-SHP-015](../rules/br-shp-015-dispatch-handover-timestamp.md) | Preserved | — |
| Tracking number already assigned to another shipment | [BR-SHP-010](../rules/br-shp-010-tracking-number-permanence.md) | Preserved | — |
| Dispatch conflict (conflicting tracking number, carrier, or handover timestamp) | [BR-SHP-010](../rules/br-shp-010-tracking-number-permanence.md), [BR-GEN-001](../rules/br-gen-001-repeated-requests.md) | Preserved | — |

# What happens next

| Trigger event | Consumer | Reaction / Action | Announces |
| :---- | :---- | :---- | :---- |
| [Shipment Dispatched](../events/shipping.md#shipment-dispatched) | [Ordering](../contexts/ordering.md) | [ORD-R005](../reactions/ordering.md#ord-r005-record-dispatch): marks order `dispatched` with carrier, tracking number, and handover timestamp | — |
| [Shipment Dispatched](../events/shipping.md#shipment-dispatched) | Notifications | Sends dispatch notice with tracking number ([FR-NTF-006](../requirements/notifications.md)) | — |

# Rules applied

[BR-SHP-008](../rules/br-shp-008-dispatch-of-picked-shipments.md) · [BR-SHP-009](../rules/br-shp-009-tracking-number-form.md) · [BR-SHP-010](../rules/br-shp-010-tracking-number-permanence.md) · [BR-SHP-015](../rules/br-shp-015-dispatch-handover-timestamp.md) · [BR-GEN-001](../rules/br-gen-001-repeated-requests.md)

# Requirements

[FR-SHP-004](../requirements/shipping.md) · [FR-SHP-005](../requirements/shipping.md) · [FR-GEN-001](../requirements/general.md#requesters) · [FR-GEN-003](../requirements/general.md#requesters)

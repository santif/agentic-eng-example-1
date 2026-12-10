---
type: Use Case
title: "UC-008 Report a delivery outcome"
description: "Dispatching carrier records delivery or permanent delivery failure for a dispatched shipment."
tags: [shipping, command, delivery]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T12:36:00-03:00" }
x-spec-id: UC-008
x-spec-operation-kind: command
x-spec-trigger: actor
x-spec-validation-mode: short-circuit
---

# Goal

The dispatching [carrier](../concepts/carrier.md) records the single terminal [delivery outcome](../concepts/delivery-outcome.md) for a `dispatched` [shipment](../concepts/shipment.md).

# Actors and context

- Primary actor: [carrier](../concepts/carrier.md) (automated system)
- Owning context: [Shipping](../contexts/shipping.md)

# Trigger

The [carrier](../concepts/carrier.md) submits a [delivery outcome](../concepts/delivery-outcome.md) report specifying [order number](../concepts/order-number.md) and either `delivered` (with delivery timestamp in [Shop time](../concepts/order-cut-off.md#shop-time)) or `failed` (with [failure reason](../concepts/delivery-outcome.md#failure-reason)).

# Required inputs

- Trigger inputs: authenticated [carrier](../concepts/carrier.md) identifier, [order number](../concepts/order-number.md), [delivery outcome](../concepts/delivery-outcome.md).
- Reference inputs: current [Shop time](../concepts/order-cut-off.md#shop-time); stored [shipment](../concepts/shipment.md) record (including dispatching carrier identifier and physical `handover timestamp`).

# Preconditions

The [carrier](../concepts/carrier.md) is authenticated ([FR-GEN-001](../requirements/general.md#requesters)).

# Main success scenario

1. Shipping locates the [shipment](../concepts/shipment.md) by [order number](../concepts/order-number.md) and evaluates dispatching [carrier](../concepts/carrier.md) authority ([BR-SHP-014](../rules/br-shp-014-dispatching-carrier-authority.md)) plus repeated-report idempotence for already concluded shipments ([BR-SHP-011](../rules/br-shp-011-one-delivery-outcome.md), [BR-GEN-001](../rules/br-gen-001-repeated-requests.md)).
2. For a fresh `delivered` [delivery outcome](../concepts/delivery-outcome.md), Shipping verifies stage `dispatched` ([BR-SHP-011](../rules/br-shp-011-one-delivery-outcome.md)), verifies that the authenticated carrier matches the dispatching carrier ([BR-SHP-014](../rules/br-shp-014-dispatching-carrier-authority.md)), and verifies that `handover timestamp <= delivery timestamp <= current Shop time` ([BR-SHP-013](../rules/br-shp-013-delivery-outcome-timestamp.md)).
3. Shipping records the delivery timestamp and transitions the shipment to terminal stage `delivered`.
4. Shipping returns acceptance synchronously to the carrier and announces [Shipment Delivered](../events/shipping.md#shipment-delivered).

# Extensions

- **1a. Shipment stands in `delivered` or `delivery failed`, carrier matches dispatching carrier, and reported outcome equals the recorded outcome.** Shipping returns original acceptance locally while preserving state ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md)).
- **1b. Shipment stands in `delivered` or `delivery failed` and either carrier or outcome conflicts with the recorded dispatch or outcome.** Shipping refuses as an outcome or carrier conflict while preserving state ([BR-SHP-011](../rules/br-shp-011-one-delivery-outcome.md), [BR-SHP-014](../rules/br-shp-014-dispatching-carrier-authority.md)).
- **2a. Outcome is `failed` with [failure reason](../concepts/delivery-outcome.md#failure-reason).** Following stage ([BR-SHP-011](../rules/br-shp-011-one-delivery-outcome.md)), dispatching carrier ([BR-SHP-014](../rules/br-shp-014-dispatching-carrier-authority.md)), and closed `failure reason` (`recipient absent`, `parcel damaged`, or `parcel lost`) verification, Shipping records the failure reason, transitions the shipment to terminal stage `delivery failed`, returns acceptance to the carrier, and announces [Delivery Failed](../events/shipping.md#delivery-failed).
- **2b. Order number differs from every stored shipment, or shipment stands in `awaiting picking`, `picked`, `unfulfillable`, or `cancelled`.** Shipping refuses locally while preserving state ([BR-SHP-011](../rules/br-shp-011-one-delivery-outcome.md)).
- **2c. Reporting carrier differs from dispatching carrier.** Shipping refuses locally while preserving state ([BR-SHP-014](../rules/br-shp-014-dispatching-carrier-authority.md)).
- **2d. Reported delivery timestamp falls earlier than physical `handover timestamp` or later than `current Shop time`.** Shipping refuses locally while preserving state ([BR-SHP-013](../rules/br-shp-013-delivery-outcome-timestamp.md)).
- **2e. Failure reason is missing or differs from `recipient absent`, `parcel damaged`, and `parcel lost` when outcome is `failed`.** Shipping refuses locally with `failure-reason-unknown` while preserving state ([delivery outcome](../concepts/delivery-outcome.md#failure-reason)).
- **2f. Outcome type differs from `delivered` and `failed`.** Shipping refuses locally with `delivery-outcome-unknown` while preserving state ([delivery outcome](../concepts/delivery-outcome.md)).
- **2g. Outcome is `delivered` and `delivered_at` is missing.** Shipping refuses locally with `delivery-timestamp-missing` while preserving state ([BR-SHP-013](../rules/br-shp-013-delivery-outcome-timestamp.md)).

# Refusal outcomes

| Refusal outcome | Triggering rule | State impact | Output events |
| :---- | :---- | :---- | :---- |
| Order number differs from every stored shipment | [BR-SHP-011](../rules/br-shp-011-one-delivery-outcome.md) | Preserved | — |
| Shipment stage requires `dispatched` | [BR-SHP-011](../rules/br-shp-011-one-delivery-outcome.md) | Preserved | — |
| Reporting carrier differs from dispatching carrier | [BR-SHP-014](../rules/br-shp-014-dispatching-carrier-authority.md) | Preserved | — |
| Delivery outcome type requires `delivered` or `failed` | [delivery outcome](../concepts/delivery-outcome.md) | Preserved | — |
| Delivery timestamp missing on `delivered` outcome | [BR-SHP-013](../rules/br-shp-013-delivery-outcome-timestamp.md) | Preserved | — |
| Delivery timestamp falls earlier than physical handover timestamp or later than current Shop time | [BR-SHP-013](../rules/br-shp-013-delivery-outcome-timestamp.md) | Preserved | — |
| Failure reason requires `recipient absent`, `parcel damaged`, or `parcel lost` | [delivery outcome](../concepts/delivery-outcome.md#failure-reason) | Preserved | — |
| Delivery outcome conflict | [BR-SHP-011](../rules/br-shp-011-one-delivery-outcome.md), [BR-GEN-001](../rules/br-gen-001-repeated-requests.md) | Preserved | — |

# What happens next

Following [Shipment Delivered](../events/shipping.md#shipment-delivered):

| Trigger event | Consumer | Reaction / Action | Announces |
| :---- | :---- | :---- | :---- |
| [Shipment Delivered](../events/shipping.md#shipment-delivered) | [Ordering](../contexts/ordering.md) | [ORD-R006](../reactions/ordering.md#ord-r006-record-delivery): marks order `delivered` and starts 48-hour line refund window | — |
| [Shipment Delivered](../events/shipping.md#shipment-delivered) | Notifications | Sends delivery notice ([FR-NTF-007](../requirements/notifications.md)) | — |

Following [Delivery Failed](../events/shipping.md#delivery-failed):

| Trigger event | Consumer | Reaction / Action | Announces |
| :---- | :---- | :---- | :---- |
| [Delivery Failed](../events/shipping.md#delivery-failed) | [Ordering](../contexts/ordering.md) | [ORD-R007](../reactions/ordering.md#ord-r007-record-delivery-failure): marks order `undelivered` and resolves delivery refund entitlement | [Order Undelivered](../events/ordering.md#order-undelivered), plus [Refund Granted](../events/ordering.md#refund-granted) when `parcel lost`/`parcel damaged` and `final total >= 0.01` |
| [Order Undelivered](../events/ordering.md#order-undelivered) | Notifications | Sends failed-delivery notice with Ordering refund decision ([FR-NTF-008](../requirements/notifications.md)) | — |
| [Refund Granted](../events/ordering.md#refund-granted) | [Billing](../contexts/billing.md) | [BIL-R004](../reactions/billing.md#bil-r004-pay-refund): pays refund from captured payment (or holds while capture awaits provider settlement) | [Payment Refunded](../events/billing.md#payment-refunded) |
| [Payment Refunded](../events/billing.md#payment-refunded) | [Ordering](../contexts/ordering.md) | [ORD-R009](../reactions/ordering.md#ord-r009-record-refund-payout): marks refund `paid` and updates view | — |
| [Payment Refunded](../events/billing.md#payment-refunded) | Notifications | Sends refund payout notice ([FR-NTF-009](../requirements/notifications.md)) | — |

# Rules applied

[BR-SHP-011](../rules/br-shp-011-one-delivery-outcome.md) · [BR-SHP-013](../rules/br-shp-013-delivery-outcome-timestamp.md) · [BR-SHP-014](../rules/br-shp-014-dispatching-carrier-authority.md) · [BR-GEN-001](../rules/br-gen-001-repeated-requests.md)

# Downstream rules

[BR-ORD-020](../rules/br-ord-020-refund-on-failed-delivery.md) · [BR-BIL-007](../rules/br-bil-007-refund-limit.md) · [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)

# Requirements

[FR-SHP-006](../requirements/shipping.md) · [FR-GEN-001](../requirements/general.md#requesters) · [FR-GEN-003](../requirements/general.md#requesters)

---
type: Use Case
title: "UC-006 Pick a shipment"
description: "Picker submits a complete picking result at or after cut-off, initiating final total calculation and capture."
tags: [shipping, command, picking]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-id: UC-006
x-spec-operation-kind: command
x-spec-trigger: actor
x-spec-validation-mode: accumulate
---

# Goal

A [picker](../concepts/picker.md) records the complete [picking result](../concepts/picking-result.md) of a [shipment](../concepts/shipment.md) so [Ordering](../contexts/ordering.md) finalizes the order total and [Billing](../contexts/billing.md) settles payment.

# Actors and context

- Primary actor: [picker](../concepts/picker.md)
- Owning context: [Shipping](../contexts/shipping.md)

# Trigger

The [picker](../concepts/picker.md) submits a [picking result](../concepts/picking-result.md) specifying [request identifier](../concepts/request-identifier.md), [order number](../concepts/order-number.md), and one [picked quantity](../concepts/shipment-line.md#picked-quantity) per [product code](../concepts/product-code.md).

# Required inputs

- Trigger inputs: authenticated [picker](../concepts/picker.md) identifier, [request identifier](../concepts/request-identifier.md), [order number](../concepts/order-number.md), line picking entries.
- Reference inputs: current [Shop time](../concepts/order-cut-off.md#shop-time); stored [shipment](../concepts/shipment.md) record; recorded prior requests for this requester.

# Preconditions

The [picker](../concepts/picker.md) is authenticated ([FR-GEN-001](../requirements/general.md#requesters)). The success path requires the [shipment](../concepts/shipment.md) to stand in `awaiting picking` at or after cut-off ([UC-005](uc-005-view-the-picking-list.md)); submissions outside that condition follow extensions 2a and 2b.

# Main success scenario

1. Shipping verifies [request identifier](../concepts/request-identifier.md) idempotence ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md)).
2. Shipping verifies [shipment](../concepts/shipment.md) existence for the [order number](../concepts/order-number.md), stage `awaiting picking`, and `now >=` [order cut-off](../concepts/order-cut-off.md) ([BR-SHP-002](../rules/br-shp-002-picking-after-cut-off.md)).
3. Shipping validates the [picking result](../concepts/picking-result.md) together (`accumulate` phase): one-to-one line coverage ([BR-SHP-006](../rules/br-shp-006-complete-picking-result.md)), picked weight bounds ([BR-SHP-003](../rules/br-shp-003-weight-tolerance.md), [BR-SHP-004](../rules/br-shp-004-picked-weight.md)), and picked piece-count bounds ([BR-SHP-005](../rules/br-shp-005-picked-piece-count.md)).
4. Shipping classifies the picking result ([BR-SHP-007](../rules/br-shp-007-unfulfillable-shipment.md)): when at least one line carries a positive [picked quantity](../concepts/shipment-line.md#picked-quantity), Shipping records the picking result with its `picking timestamp` (`current Shop time`) and transitions the shipment to stage `picked`.
5. Shipping returns dispatch-ready confirmation synchronously to the [picker](../concepts/picker.md) and announces [Shipment Picked](../events/shipping.md#shipment-picked).

# Extensions

- **1a. Repeated request with identical request identifier and identical request details.** Shipping returns the original response while preserving state ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md)).
- **1b. Request identifier reused with conflicting request details.** Shipping refuses with a request-identifier conflict while preserving state.
- **2a. Shipment already stands in `picked` or `unfulfillable` under a fresh request identifier.** When the submitted line quantities match the recorded picking result identically, Shipping returns the original confirmation while preserving state ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md)); when any submitted quantity differs from the recorded picking result, Shipping refuses as a picking conflict while preserving state.
- **2b. Order number differs from every stored shipment, stage is `dispatched`, `delivered`, `delivery failed`, or `cancelled`, or `now < order cut-off`.** Shipping refuses locally, stating the stage or cut-off cause. When the shipment stands in `cancelled`, the picker returns the gathered produce to stock.
- **3a. One or more line coverage or quantity-bound checks are violated.** Shipping refuses locally and returns every strict-subset, duplicated, extra-code, or boundary-violating line together with its upper weight limit (or requested piece count) while preserving state. For an overweight weighed line, the picker removes produce, re-weighs the bag, and resubmits the picking result.
- **4a. Every picked quantity equals `0` ([BR-SHP-007](../rules/br-shp-007-unfulfillable-shipment.md)).** Shipping records the picking result with its `picking timestamp`, transitions the shipment to terminal stage `unfulfillable`, returns unfulfillable status to the picker, and announces [Shipment Unfulfillable](../events/shipping.md#shipment-unfulfillable).

# Refusal outcomes

| Refusal outcome | Triggering rule | State impact | Output events |
| :---- | :---- | :---- | :---- |
| Request identifier conflict | [BR-GEN-001](../rules/br-gen-001-repeated-requests.md) | Preserved | — |
| Picking conflict on already picked or unfulfillable shipment | [BR-GEN-001](../rules/br-gen-001-repeated-requests.md), [BR-SHP-002](../rules/br-shp-002-picking-after-cut-off.md) | Preserved | — |
| Shipment stage or cut-off guard violated (cause named) | [BR-SHP-002](../rules/br-shp-002-picking-after-cut-off.md) | Preserved | — |
| Accumulated picking validation violations (affected lines and limits) | [BR-SHP-004](../rules/br-shp-004-picked-weight.md), [BR-SHP-005](../rules/br-shp-005-picked-piece-count.md), [BR-SHP-006](../rules/br-shp-006-complete-picking-result.md) | Preserved | — |

# What happens next

Following [Shipment Picked](../events/shipping.md#shipment-picked):

| Trigger event | Consumer | Reaction / Action | Announces |
| :---- | :---- | :---- | :---- |
| [Shipment Picked](../events/shipping.md#shipment-picked) | [Ordering](../contexts/ordering.md) | [ORD-R004](../reactions/ordering.md#ord-r004-finalize-order-total): calculates final amounts and marks order `finalized` | [Order Total Finalized](../events/ordering.md#order-total-finalized) |
| [Order Total Finalized](../events/ordering.md#order-total-finalized) | [Billing](../contexts/billing.md) | [BIL-R003](../reactions/billing.md#bil-r003-capture-payment): captures final total, releases remainder, and pays any held refunds | [Payment Captured](../events/billing.md#payment-captured) (plus [Payment Refunded](../events/billing.md#payment-refunded) for held refunds) |
| [Order Total Finalized](../events/ordering.md#order-total-finalized) | Notifications | Sends final total and picked quantities notice ([FR-NTF-005](../requirements/notifications.md)) | — |
| [Payment Captured](../events/billing.md#payment-captured) | [Ordering](../contexts/ordering.md) | [ORD-R008](../reactions/ordering.md#ord-r008-record-billing-fact): records capture in customer view | — |
| [Payment Refunded](../events/billing.md#payment-refunded) (when held refunds exist) | [Ordering](../contexts/ordering.md) | [ORD-R009](../reactions/ordering.md#ord-r009-record-refund-payout): transitions held refunds to `paid` | — |
| [Payment Refunded](../events/billing.md#payment-refunded) (when held refunds exist) | Notifications | Sends refund payout notice ([FR-NTF-009](../requirements/notifications.md)) | — |

Following [Shipment Unfulfillable](../events/shipping.md#shipment-unfulfillable):

| Trigger event | Consumer | Reaction / Action | Announces |
| :---- | :---- | :---- | :---- |
| [Shipment Unfulfillable](../events/shipping.md#shipment-unfulfillable) | [Ordering](../contexts/ordering.md) | [ORD-R003](../reactions/ordering.md#ord-r003-cancel-unfulfillable-order): cancels order with reason `shipment unfulfillable` | [Order Cancelled](../events/ordering.md#order-cancelled) |
| [Order Cancelled](../events/ordering.md#order-cancelled) | [Billing](../contexts/billing.md) | [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation): voids authorized payment | [Payment Voided](../events/billing.md#payment-voided) |
| [Order Cancelled](../events/ordering.md#order-cancelled) | [Shipping](../contexts/shipping.md) | [SHP-R002](../reactions/shipping.md#shp-r002-cancel-shipment-before-handover): observes terminal stage `unfulfillable`; preserves state | — |
| [Order Cancelled](../events/ordering.md#order-cancelled) | Notifications | Sends cancellation notice ([FR-NTF-004](../requirements/notifications.md)) | — |
| [Payment Voided](../events/billing.md#payment-voided) | [Ordering](../contexts/ordering.md) | [ORD-R008](../reactions/ordering.md#ord-r008-record-billing-fact): records [released amount](../concepts/payment.md#released-amount) in customer view | — |

Dispatch ([UC-007](uc-007-dispatch-a-shipment.md)) proceeds independently of finalization and capture completion.

# Rules applied

[BR-SHP-002](../rules/br-shp-002-picking-after-cut-off.md) · [BR-SHP-003](../rules/br-shp-003-weight-tolerance.md) · [BR-SHP-004](../rules/br-shp-004-picked-weight.md) · [BR-SHP-005](../rules/br-shp-005-picked-piece-count.md) · [BR-SHP-006](../rules/br-shp-006-complete-picking-result.md) · [BR-SHP-007](../rules/br-shp-007-unfulfillable-shipment.md) · [BR-GEN-001](../rules/br-gen-001-repeated-requests.md)

# Downstream rules

[BR-ORD-009](../rules/br-ord-009-agreed-price.md) · [BR-ORD-010](../rules/br-ord-010-exact-line-amount.md) · [BR-ORD-011](../rules/br-ord-011-merchandise-total.md) · [BR-ORD-012](../rules/br-ord-012-line-amounts.md) · [BR-ORD-016](../rules/br-ord-016-final-total.md) · [BR-ORD-019](../rules/br-ord-019-automatic-cancellation.md) · [BR-BIL-004](../rules/br-bil-004-captured-amount.md) · [BR-BIL-005](../rules/br-bil-005-capture-within-authorization.md) · [BR-BIL-006](../rules/br-bil-006-payment-of-a-cancelled-order.md) · [BR-BIL-007](../rules/br-bil-007-refund-limit.md) · [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md) · [BR-SHP-012](../rules/br-shp-012-shipment-of-a-cancelled-order.md)

# Requirements

[FR-SHP-003](../requirements/shipping.md) · [FR-SHP-004](../requirements/shipping.md) · [FR-GEN-001](../requirements/general.md#requesters) · [FR-GEN-003](../requirements/general.md#requesters)

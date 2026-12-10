---
type: Reaction Catalog
title: "Ordering reactions"
description: "This catalog specifies the asynchronous event reactions owned by Ordering, covering decision reactions ORD-R001 through ORD-R007 and ORD-R009 plus view-update reaction ORD-R008."
tags: [ordering, reaction]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
---

# Overview

Ordering executes eight decision reactions (`ORD-R001` through `ORD-R007`, and `ORD-R009`) and one view-update reaction (`ORD-R008`). Every reaction handles each distinct event identifier once ([FR-GEN-008](../requirements/general.md#contexts-and-announcements)) and records each distinct handled event once in the order's chronological event history ([FR-GEN-012](../requirements/general.md#history-and-time)). Events emitted by one context for the same order number are delivered and applied in emission order ([FR-GEN-011](../requirements/general.md#contexts-and-announcements)).

# Reactions

## ORD-R001 Confirm order

- **Trigger event:** [Payment Authorized](../events/billing.md#payment-authorized)
- **Target subject:** [order](../concepts/order.md)
- **Required inputs:** Stored order record matching [order number](../concepts/order-number.md); [authorized amount](../concepts/payment.md#authorized-amount) from event; current [Shop time](../concepts/order-cut-off.md#shop-time).
- **Stage behavior:**

| Current order stage | Action | Output events |
| :---- | :---- | :---- |
| `awaiting payment` | Transition to `confirmed` with confirmation timestamp; record authorized amount and payment status `authorized` in customer view; append event to history. | [Order Confirmed](../events/ordering.md#order-confirmed) |
| `confirmed`, `finalized`, `dispatched`, `delivered`, `undelivered` (repeated delivery) | Preserve existing stage; append event to history if its event identifier is new. | — |
| `cancelled` (concurrent cancellation race) | Preserve stage `cancelled`; record authorized amount in history while Billing voids the authorization via [BIL-R002](billing.md#bil-r002-handle-order-cancellation) (which announces [Payment Voided](../events/billing.md#payment-voided) subsequently in Billing emission order). | — |

- **Rules applied:** [BR-ORD-017](../rules/br-ord-017-confirmation.md)
- **Requirements:** [FR-ORD-006](../requirements/ordering.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-009](../requirements/general.md#contexts-and-announcements), [FR-GEN-012](../requirements/general.md#history-and-time)
- **Idempotence:** Repeated event identifiers preserve order state and event history intact.

## ORD-R002 Cancel lapsed-payment order

- **Trigger event:** [Payment Lapsed](../events/billing.md#payment-lapsed)
- **Target subject:** [order](../concepts/order.md)
- **Required inputs:** Stored order record matching [order number](../concepts/order-number.md); current [Shop time](../concepts/order-cut-off.md#shop-time).
- **Stage behavior:**

| Current order stage | Action | Output events |
| :---- | :---- | :---- |
| `awaiting payment` | Transition to `cancelled` with reason `payment lapsed` and cancellation timestamp; display payment status `closed at 0.00` in customer view; append event to history. | [Order Cancelled](../events/ordering.md#order-cancelled) |
| `cancelled` (concurrent cancellation race) | Preserve existing stage and original cancellation reason; keep displayed payment status `closed at 0.00` in customer view (identical to a `closed` payment); append event to history if its event identifier is new. | — |
| `confirmed`, `finalized`, `dispatched`, `delivered`, `undelivered` (contingency) | Preserve existing stage; append event to history if its event identifier is new. | — |

- **Rules applied:** [BR-ORD-019](../rules/br-ord-019-automatic-cancellation.md)
- **Requirements:** [FR-ORD-008](../requirements/ordering.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-009](../requirements/general.md#contexts-and-announcements), [FR-GEN-012](../requirements/general.md#history-and-time)
- **Idempotence:** Repeated event identifiers preserve order state and event history intact.

## ORD-R003 Cancel unfulfillable order

- **Trigger event:** [Shipment Unfulfillable](../events/shipping.md#shipment-unfulfillable)
- **Target subject:** [order](../concepts/order.md)
- **Required inputs:** Stored order record matching [order number](../concepts/order-number.md); current [Shop time](../concepts/order-cut-off.md#shop-time).
- **Stage behavior:**

| Current order stage | Action | Output events |
| :---- | :---- | :---- |
| `confirmed` | Transition to `cancelled` with reason `shipment unfulfillable` and cancellation timestamp; append event to history. | [Order Cancelled](../events/ordering.md#order-cancelled) |
| `cancelled` (concurrent cancellation race) | Preserve existing stage and original cancellation reason; append event to history if its event identifier is new. | — |
| `awaiting payment`, `finalized`, `dispatched`, `delivered`, `undelivered` (contingency) | Preserve existing stage; append event to history if its event identifier is new. | — |

- **Rules applied:** [BR-ORD-019](../rules/br-ord-019-automatic-cancellation.md)
- **Requirements:** [FR-ORD-008](../requirements/ordering.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-012](../requirements/general.md#history-and-time)
- **Idempotence:** Repeated event identifiers preserve order state and event history intact.

## ORD-R004 Finalize order total

- **Trigger event:** [Shipment Picked](../events/shipping.md#shipment-picked)
- **Target subject:** [order](../concepts/order.md)
- **Required inputs:** Stored order record matching [order number](../concepts/order-number.md); picked quantities per [product code](../concepts/product-code.md) from event; current [Shop time](../concepts/order-cut-off.md#shop-time).
- **Stage behavior:**

| Current order stage | Action | Output events |
| :---- | :---- | :---- |
| `confirmed` | Match picked quantities to order lines by product code; compute [exact line amounts](../concepts/line-amount.md#exact-line-amount), [final merchandise total](../concepts/merchandise-total.md#final-merchandise-total), [final line amounts](../concepts/line-amount.md#final-line-amount), and [final total](../concepts/order-total.md#final-total); transition to `finalized`; append event to history. | [Order Total Finalized](../events/ordering.md#order-total-finalized) |
| `finalized`, `dispatched`, `delivered`, `undelivered` (repeated delivery) | Preserve existing stage; append event to history if its event identifier is new. | — |
| `cancelled` (concurrent cancellation race) | Preserve stage `cancelled`; append event to history if its event identifier is new. | — |
| `awaiting payment` (contingency) | Preserve existing stage; append event to history if its event identifier is new. | — |

- **Rules applied:** [BR-ORD-009](../rules/br-ord-009-agreed-price.md), [BR-ORD-010](../rules/br-ord-010-exact-line-amount.md), [BR-ORD-011](../rules/br-ord-011-merchandise-total.md), [BR-ORD-012](../rules/br-ord-012-line-amounts.md), [BR-ORD-016](../rules/br-ord-016-final-total.md)
- **Requirements:** [FR-ORD-009](../requirements/ordering.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-009](../requirements/general.md#contexts-and-announcements), [FR-GEN-012](../requirements/general.md#history-and-time), [FR-GEN-011](../requirements/general.md#contexts-and-announcements)
- **Idempotence:** Repeated event identifiers preserve finalized amounts and event history intact.

## ORD-R005 Record dispatch

- **Trigger event:** [Shipment Dispatched](../events/shipping.md#shipment-dispatched)
- **Target subject:** [order](../concepts/order.md)
- **Required inputs:** Stored order record matching [order number](../concepts/order-number.md); [carrier](../concepts/carrier.md) identifier, [tracking number](../concepts/tracking-number.md), and handover timestamp from event.
- **Stage behavior:**

| Current order stage | Action | Output events |
| :---- | :---- | :---- |
| `finalized` | Record carrier identifier, tracking number, and handover timestamp; transition to `dispatched`; append event to history. | — |
| `dispatched`, `delivered`, `undelivered` (repeated delivery) | Preserve existing stage and tracking number; append event to history if its event identifier is new. | — |
| `cancelled` (post-handover cancellation race) | Preserve stage `cancelled` (the customer view displays tracking numbers exclusively for `dispatched`, `delivered`, and `undelivered` orders); append event to history if its event identifier is new. | — |
| `awaiting payment`, `confirmed` (contingency) | Preserve existing stage (emission-order delivery and application from Shipping under [FR-GEN-011](../requirements/general.md#contexts-and-announcements) applies `Shipment Picked` prior to `Shipment Dispatched`); append event to history if its event identifier is new. | — |

- **Requirements:** [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-009](../requirements/general.md#contexts-and-announcements), [FR-GEN-012](../requirements/general.md#history-and-time), [FR-GEN-011](../requirements/general.md#contexts-and-announcements)
- **Idempotence:** Repeated event identifiers preserve stage, tracking number, and event history.

## ORD-R006 Record delivery

- **Trigger event:** [Shipment Delivered](../events/shipping.md#shipment-delivered)
- **Target subject:** [order](../concepts/order.md)
- **Required inputs:** Stored order record matching [order number](../concepts/order-number.md); delivery timestamp from event.
- **Stage behavior:**

| Current order stage | Action | Output events |
| :---- | :---- | :---- |
| `dispatched` | Record delivery timestamp (establishing the 48-hour line refund window start); transition to `delivered`; append event to history. | — |
| `delivered` (repeated delivery) | Preserve existing stage and delivery timestamp; append event to history if its event identifier is new. | — |
| `cancelled` (post-handover cancellation race) | Preserve stage `cancelled`; append event to history if its event identifier is new. | — |
| `awaiting payment`, `confirmed`, `finalized`, `undelivered` (contingency) | Preserve existing stage (emission-order delivery and application from Shipping under [FR-GEN-011](../requirements/general.md#contexts-and-announcements) applies `Shipment Dispatched` prior to `Shipment Delivered`); append event to history if its event identifier is new. | — |

- **Requirements:** [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-012](../requirements/general.md#history-and-time), [FR-GEN-011](../requirements/general.md#contexts-and-announcements)
- **Idempotence:** Repeated event identifiers preserve stage, delivery timestamp, and event history.

## ORD-R007 Record delivery failure

- **Trigger event:** [Delivery Failed](../events/shipping.md#delivery-failed)
- **Target subject:** [order](../concepts/order.md) and [refund](../concepts/refund.md)
- **Required inputs:** Stored order record matching [order number](../concepts/order-number.md); [failure reason](../concepts/delivery-outcome.md#failure-reason) from event; unique [refund reference](../concepts/refund-reference.md) sequence; current [Shop time](../concepts/order-cut-off.md#shop-time).
- **Stage behavior:**

| Current order stage and condition | Action | Output events |
| :---- | :---- | :---- |
| `dispatched`, `parcel lost` or `parcel damaged`, `final total >= 0.01` | Record failure reason; transition to `undelivered`; assign refund reference and create delivery refund in stage `granted` for [final total](../concepts/order-total.md#final-total); append event to history. | [Order Undelivered](../events/ordering.md#order-undelivered), [Refund Granted](../events/ordering.md#refund-granted) |
| `dispatched`, (`recipient absent` or `final total = 0.00`) | Record failure reason; transition to `undelivered`; settle refund entitlement at `0.00`; append event to history. | [Order Undelivered](../events/ordering.md#order-undelivered) |
| `undelivered` (repeated delivery) | Preserve existing stage and granted refund; append event to history if its event identifier is new. | — |
| `cancelled` (post-handover cancellation race) | Preserve stage `cancelled`; append event to history if its event identifier is new. | — |
| `awaiting payment`, `confirmed`, `finalized`, `delivered` (contingency) | Preserve existing stage (emission-order delivery and application from Shipping under [FR-GEN-011](../requirements/general.md#contexts-and-announcements) applies `Shipment Dispatched` prior to `Delivery Failed`); append event to history if its event identifier is new. | — |

- **Rules applied:** [BR-ORD-020](../rules/br-ord-020-refund-on-failed-delivery.md)
- **Requirements:** [FR-ORD-010](../requirements/ordering.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-012](../requirements/general.md#history-and-time), [FR-GEN-011](../requirements/general.md#contexts-and-announcements)
- **Idempotence:** Repeated event identifiers preserve stage and keep at most one delivery refund.

## ORD-R008 Record billing fact

- **Trigger event:** [Payment Declined](../events/billing.md#payment-declined), [Payment Captured](../events/billing.md#payment-captured), or [Payment Voided](../events/billing.md#payment-voided)
- **Target subject:** Customer tracking view ([UC-010](../use-cases/uc-010-track-an-order.md)) (view update)
- **Required inputs:** Order tracking view matching [order number](../concepts/order-number.md); event fields, event identifier, and occurrence timestamp.
- **Stage behavior:**

| Trigger event | View update | Order stage impact | Output events |
| :---- | :---- | :---- | :---- |
| `Payment Declined` | Record latest [decline reason](../concepts/payment-attempt.md#decline-reason) (delivered and applied in Billing emission order under [FR-GEN-011](../requirements/general.md#contexts-and-announcements)); append event to history. | Preserved | — |
| `Payment Captured` | Record [captured amount](../concepts/payment.md#captured-amount), [released amount](../concepts/payment.md#released-amount), and displayed payment status `captured`; append event to history. | Preserved | — |
| `Payment Voided` | Record [released amount](../concepts/payment.md#released-amount) and displayed payment status `voided`; append event to history. | Preserved | — |

- **Requirements:** [FR-ORD-012](../requirements/ordering.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-009](../requirements/general.md#contexts-and-announcements), [FR-GEN-012](../requirements/general.md#history-and-time), [FR-GEN-013](../requirements/general.md#history-and-time), [FR-GEN-011](../requirements/general.md#contexts-and-announcements)
- **Idempotence:** Repeated event identifiers preserve the customer view intact; emission-order application from Billing under [FR-GEN-011](../requirements/general.md#contexts-and-announcements) keeps latest decline reason aligned with Billing emission order.

## ORD-R009 Record refund payout

- **Trigger event:** [Payment Refunded](../events/billing.md#payment-refunded)
- **Target subject:** [refund](../concepts/refund.md) and customer tracking view ([UC-010](../use-cases/uc-010-track-an-order.md))
- **Required inputs:** Stored order and matching [refund](../concepts/refund.md) record by [refund reference](../concepts/refund-reference.md); payout amount and occurrence timestamp from event.
- **Stage behavior:**

| Current refund stage | Action | Output events |
| :---- | :---- | :---- |
| `granted` | Transition matching refund to terminal stage `paid` with payout timestamp; recompute view's cumulative refunded amount as the exact sum of all unique `paid` refunds on the order; append event to history. | — |
| `paid` (repeated delivery) | Preserve terminal stage `paid` and cumulative refunded amount; append event to history if its event identifier is new. | — |

- **Requirements:** [FR-ORD-012](../requirements/ordering.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-009](../requirements/general.md#contexts-and-announcements), [FR-GEN-012](../requirements/general.md#history-and-time)
- **Idempotence:** Computing cumulative refunded amount from unique `paid` refund references produces the identical customer view across any settlement order of multiple `Payment Refunded` events.

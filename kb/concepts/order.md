---
type: Noun Concept
title: "order"
description: "An order is a customer agreement specifying products, requested quantities, delivery date, delivery address, agreed prices, and totals."
tags: [ordering, billing, shipping, subject, lifecycle]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T09:45:00Z" }
x-spec-concept-kind: subject
x-spec-owner-context: ordering
---

# Definition

A commercial agreement initiated by a [customer](customer.md) for the Shop to deliver stated [quantities](quantity.md) of [products](product.md) to a [delivery address](delivery-address.md) on a [delivery date](delivery-date.md) at prices fixed at placement.

# Classification

- Concept kind: `subject`
- Owner context: [Ordering](../contexts/ordering.md)

# Structure

- Identified permanently by an [order number](order-number.md).
- Whole composed of one or more [order lines](order-line.md), identified within the order by [product code](product-code.md).
- **Placed agreement** (permanent fields fixed at placement and retained across every stage): [order number](order-number.md), [customer](customer.md) identifier, placement timestamp, [delivery date](delivery-date.md), [delivery address](delivery-address.md), optional `delivery note` (customer delivery instructions supplied at placement under [BR-ORD-027](../rules/br-ord-027-delivery-note-form.md)), [order cut-off](order-cut-off.md), ordered [order lines](order-line.md) (each with [product code](product-code.md), product name, [selling method](product.md#selling-method), [requested quantity](order-line.md#requested-quantity), [agreed price](order-line.md#agreed-price), and [estimated line amount](line-amount.md#estimated-line-amount)), [delivery fee](delivery-fee.md), [estimated merchandise total](merchandise-total.md#estimated-merchandise-total), [estimated total](order-total.md#estimated-total), [maximum merchandise total](merchandise-total.md#maximum-merchandise-total), and [maximum total](order-total.md#maximum-total).

## stage

Forward-only categorization scheme partitioning every order into one stage:

| Stage | Meaning |
| :---- | :---- |
| `awaiting payment` | Validated and priced; payment authorization pending. |
| `confirmed` | Payment authorized; committed for picking at or after cut-off. |
| `finalized` | Shipment picked; final line amounts and final total calculated. |
| `dispatched` | Carrier collected shipment under a tracking number. |
| `delivered` | Carrier delivered shipment to recipient (terminal). |
| `undelivered` | Carrier reported permanent delivery failure (terminal). |
| `cancelled` | Terminated at `0.00` customer charge (terminal). |

## cancellation reason

Closed three-case classification present on stage `cancelled`:

- `customer request`: cancelled by customer strictly prior to cut-off ([UC-003](../use-cases/uc-003-cancel-an-order.md)).
- `payment lapsed`: cancelled upon [Payment Lapsed](../events/billing.md#payment-lapsed) ([ORD-R002](../reactions/ordering.md#ord-r002-cancel-lapsed-payment-order)).
- `shipment unfulfillable`: cancelled upon [Shipment Unfulfillable](../events/shipping.md#shipment-unfulfillable) ([ORD-R003](../reactions/ordering.md#ord-r003-cancel-unfulfillable-order)).

# Stage properties

Every row lists the full set of properties present in that stage. Line-level stage properties are defined in [order line](order-line.md#stage-properties).

| Stage | Complete set of present properties |
| :---- | :---- |
| `awaiting payment` | Placed agreement (lines in placed state) |
| `confirmed` | Placed agreement (lines in placed state); confirmation timestamp |
| `finalized` | Placed agreement with finalized lines (per-line [picked quantity](shipment-line.md#picked-quantity) and [final line amount](line-amount.md#final-line-amount)); confirmation timestamp; [final merchandise total](merchandise-total.md#final-merchandise-total); [final total](order-total.md#final-total) |
| `dispatched` | All `finalized` properties; [carrier](carrier.md) identifier; [tracking number](tracking-number.md); handover timestamp |
| `delivered` | All `dispatched` properties; delivery timestamp; set of granted or paid line [refunds](refund.md) |
| `undelivered` | All `dispatched` properties; [failure reason](delivery-outcome.md#failure-reason); either one granted or paid delivery [refund](refund.md) (`failure reason` is `parcel lost` or `parcel damaged` and `final total >= 0.01`), or `0.00` refund entitlement (`failure reason` is `recipient absent` or `final total = 0.00`) |
| `cancelled` (`payment lapsed`) | Placed agreement; [cancellation reason](#cancellation-reason) `payment lapsed`; cancellation timestamp |
| `cancelled` (`shipment unfulfillable`) | Placed agreement; confirmation timestamp; [cancellation reason](#cancellation-reason) `shipment unfulfillable`; cancellation timestamp |
| `cancelled` (`customer request` from `awaiting payment`) | Placed agreement; [cancellation reason](#cancellation-reason) `customer request`; cancellation timestamp |
| `cancelled` (`customer request` from `confirmed`) | Placed agreement; confirmation timestamp; [cancellation reason](#cancellation-reason) `customer request`; cancellation timestamp |

# Verb concepts

- a [customer](customer.md) *places* an order
- an order *includes* one or more [order lines](order-line.md)
- an order *is paid by* exactly one [payment](payment.md)
- an order *is fulfilled by* at most one [shipment](shipment.md)
- an order *gives rise to* zero or more [refunds](refund.md)

# Governing rules

[BR-ORD-002](../rules/br-ord-002-at-least-one-order-line.md) · [BR-ORD-003](../rules/br-ord-003-one-line-per-product.md) · [BR-ORD-008](../rules/br-ord-008-placement-before-cut-off.md) · [BR-ORD-013](../rules/br-ord-013-minimum-order-value.md) · [BR-ORD-016](../rules/br-ord-016-final-total.md) · [BR-ORD-017](../rules/br-ord-017-confirmation.md) · [BR-ORD-018](../rules/br-ord-018-customer-cancellation.md) · [BR-ORD-019](../rules/br-ord-019-automatic-cancellation.md) · [BR-ORD-020](../rules/br-ord-020-refund-on-failed-delivery.md) · [BR-ORD-021](../rules/br-ord-021-line-refund.md) · [BR-ORD-027](../rules/br-ord-027-delivery-note-form.md) · [BR-ORD-030](../rules/br-ord-030-customer-order-list-filtering-and-sort-order.md) · [BR-GEN-002](../rules/br-gen-002-own-orders-only.md)

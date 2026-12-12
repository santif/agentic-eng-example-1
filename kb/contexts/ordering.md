---
type: Bounded Context
title: "Ordering"
description: "Ordering manages the product range, order agreements, pricing calculations, order lifecycle, refunds, and customer order tracking."
tags: [ordering, context]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T09:45:00Z" }
---

# Purpose

Ordering owns the commercial agreement between the Shop and each [customer](../concepts/customer.md): products, quantities, delivery date, agreed prices, computed totals, order lifecycle stages, refund eligibility, and the consolidated customer tracking view.

# Owned terms

- Roles: [customer](../concepts/customer.md), [merchandiser](../concepts/merchandiser.md)
- Subjects and parts: [product](../concepts/product.md), [order](../concepts/order.md), [order line](../concepts/order-line.md), [refund](../concepts/refund.md)
- Categories: [weighed product](../concepts/weighed-product.md), [unit product](../concepts/unit-product.md)
- Composites: [delivery address](../concepts/delivery-address.md)
- Measures: [product price](../concepts/product-price.md), [line amount](../concepts/line-amount.md), [merchandise total](../concepts/merchandise-total.md), [delivery fee](../concepts/delivery-fee.md), [order total](../concepts/order-total.md)
- Temporals: [delivery date](../concepts/delivery-date.md), [order cut-off](../concepts/order-cut-off.md)
- Identifiers: [order number](../concepts/order-number.md), [product code](../concepts/product-code.md), [refund reference](../concepts/refund-reference.md)

# Shared terms

- [money amount](../concepts/money-amount.md) (shared unit with Billing)
- [quantity](../concepts/quantity.md) and [weight tolerance](../concepts/weight-tolerance.md) (shared units with Shipping)
- [request identifier](../concepts/request-identifier.md) (shared across all contexts)

# Borrowed terms

- From Shipping: [picked quantity](../concepts/shipment-line.md#picked-quantity), [tracking number](../concepts/tracking-number.md), [delivery outcome](../concepts/delivery-outcome.md), [carrier](../concepts/carrier.md)
- From Billing: [authorized amount](../concepts/payment.md#authorized-amount), [captured amount](../concepts/payment.md#captured-amount), [released amount](../concepts/payment.md#released-amount), [refunded amount](../concepts/payment.md#refunded-amount), and [decline reason](../concepts/payment-attempt.md#decline-reason) (recorded for customer tracking and refund stage settlement)

# Decides alone

- Catalogue membership, product pricing, and offer status.
- Order request validity and every monetary amount of an order.
- The [order cut-off](../concepts/order-cut-off.md) of each order.
- Order confirmation, customer cancellation, and automatic cancellation.
- Refund eligibility, refund amounts, and refund lifecycle stage (`granted` to `paid`).

# Handles requests

| Request | Actor | Use case |
| :---- | :---- | :---- |
| Place an order | [customer](../concepts/customer.md) | [UC-001](../use-cases/uc-001-place-an-order.md) |
| Cancel an order | [customer](../concepts/customer.md) | [UC-003](../use-cases/uc-003-cancel-an-order.md) |
| Request a line refund | [customer](../concepts/customer.md) | [UC-009](../use-cases/uc-009-request-a-line-refund.md) |
| Add a product | [merchandiser](../concepts/merchandiser.md) | [UC-011](../use-cases/uc-011-add-a-product.md) |
| Set a product price | [merchandiser](../concepts/merchandiser.md) | [UC-012](../use-cases/uc-012-set-a-product-price.md) |
| Change product offer status | [merchandiser](../concepts/merchandiser.md) | [UC-013](../use-cases/uc-013-change-product-offer-status.md) |

# Reacts to events

Stage matrices reside in [Ordering reactions](../reactions/ordering.md).

| Id | Trigger event | Action | Announces |
| :---- | :---- | :---- | :---- |
| [ORD-R001](../reactions/ordering.md#ord-r001-confirm-order) | [Payment Authorized](../events/billing.md#payment-authorized) | Confirms order when stage is `awaiting payment` | [Order Confirmed](../events/ordering.md#order-confirmed) |
| [ORD-R002](../reactions/ordering.md#ord-r002-cancel-lapsed-payment-order) | [Payment Lapsed](../events/billing.md#payment-lapsed) | Cancels order with reason `payment lapsed` | [Order Cancelled](../events/ordering.md#order-cancelled) |
| [ORD-R003](../reactions/ordering.md#ord-r003-cancel-unfulfillable-order) | [Shipment Unfulfillable](../events/shipping.md#shipment-unfulfillable) | Cancels order with reason `shipment unfulfillable` | [Order Cancelled](../events/ordering.md#order-cancelled) |
| [ORD-R004](../reactions/ordering.md#ord-r004-finalize-order-total) | [Shipment Picked](../events/shipping.md#shipment-picked) | Computes final line amounts and final total; marks order `finalized` | [Order Total Finalized](../events/ordering.md#order-total-finalized) |
| [ORD-R005](../reactions/ordering.md#ord-r005-record-dispatch) | [Shipment Dispatched](../events/shipping.md#shipment-dispatched) | Marks order `dispatched` with carrier, tracking number, and handover timestamp | — |
| [ORD-R006](../reactions/ordering.md#ord-r006-record-delivery) | [Shipment Delivered](../events/shipping.md#shipment-delivered) | Marks order `delivered` with delivery timestamp | — |
| [ORD-R007](../reactions/ordering.md#ord-r007-record-delivery-failure) | [Delivery Failed](../events/shipping.md#delivery-failed) | Marks order `undelivered`; grants delivery refund when `parcel lost`/`parcel damaged` and `final total >= 0.01` | [Order Undelivered](../events/ordering.md#order-undelivered), plus [Refund Granted](../events/ordering.md#refund-granted) when due |
| [ORD-R008](../reactions/ordering.md#ord-r008-record-billing-fact) | [Payment Declined](../events/billing.md#payment-declined), [Payment Captured](../events/billing.md#payment-captured), [Payment Voided](../events/billing.md#payment-voided) | Updates customer order view (view update) | — |
| [ORD-R009](../reactions/ordering.md#ord-r009-record-refund-payout) | [Payment Refunded](../events/billing.md#payment-refunded) | Transitions refund from `granted` to `paid` and updates cumulative refunded total in view | — |

# Offers views

| View | Actor | Use case |
| :---- | :---- | :---- |
| Offered product catalogue (`on offer` products only, with search, selling-method filter, deterministic sort, and cursor pagination) | [customer](../concepts/customer.md) | [UC-014](../use-cases/uc-014-browse-the-offered-catalogue.md) |
| Full product catalogue (`on offer` and `withdrawn`, with search, offer-status and selling-method filters, deterministic sort, and cursor pagination) | [merchandiser](../concepts/merchandiser.md) | [UC-015](../use-cases/uc-015-list-catalogue-products.md) |
| Customer order summary list (own orders only, with search, stage filter, deterministic sort, and cursor pagination) | [customer](../concepts/customer.md) | [UC-016](../use-cases/uc-016-list-customer-orders.md) |
| Consolidated order, payment, shipment, refund, and event history view | [customer](../concepts/customer.md) | [UC-010](../use-cases/uc-010-track-an-order.md) |

# Announces

[Order Placed](../events/ordering.md#order-placed) · [Order Confirmed](../events/ordering.md#order-confirmed) · [Order Cancelled](../events/ordering.md#order-cancelled) · [Order Total Finalized](../events/ordering.md#order-total-finalized) · [Order Undelivered](../events/ordering.md#order-undelivered) · [Refund Granted](../events/ordering.md#refund-granted)

# Functional requirements

See [Ordering requirements](../requirements/ordering.md) (`FR-ORD-001` through `FR-ORD-015`).

# External counterparties

Ordering interacts exclusively with internal Shop records and actors, operating independently during Billing or Shipping outages ([FR-GEN-010](../requirements/general.md#contexts-and-announcements)).

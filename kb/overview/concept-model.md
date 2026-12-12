---
type: Concept Model
title: "Concept model"
description: "This concept model summarizes the domain vocabulary graph, verb concepts, categorization schemes, stage-bound measures, whole-part compositions, and cross-context term boundaries."
tags: [ordering, billing, shipping]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T09:45:00Z" }
---

# Overview

The concept model organizes the Shop's 36 [noun concepts](../concepts/index.md) into verb relationships, categorization schemes, stage-bound measures, whole-part compositions, and context boundaries. Every noun concept carries an explicit classification in [Domain taxonomy](taxonomy.md). Behavioral constraints and formulas reside in [rules](../rules/index.md).

# Relationship diagram

Solid arrows represent verb concepts read from left to right. Dotted arrows represent static categorization ("is a category of").

```mermaid
flowchart LR
    customer -- places --> order
    merchandiser -- sets --> price[product price]
    product -- has --> price
    weighed[weighed product] -.-> product
    unitp[unit product] -.-> product
    order -- includes --> oline[order line]
    oline -- requests a quantity of --> product
    order -- is paid by --> payment
    payment -- is tried by --> attempt[payment attempt]
    provider[payment provider] -- answers --> attempt
    order -- gives rise to --> refund
    refund -- is paid from --> payment
    order -- is fulfilled by --> shipment
    shipment -- includes --> sline[shipment line]
    sline -- corresponds to --> oline
    picker -- states --> presult[picking result]
    presult -- states picked quantity of --> sline
    carrier -- dispatches --> shipment
    carrier -- reports --> outcome[delivery outcome]
    outcome -- concludes --> shipment
```

# Verb concepts

| Subject | Wording | Object | Multiplicity |
| :---- | :---- | :---- | :---- |
| [customer](../concepts/customer.md) | *browses* | [offered catalogue](../use-cases/uc-014-browse-the-offered-catalogue.md) | Exclusively `on offer` products. |
| [customer](../concepts/customer.md) | *places* | [order](../concepts/order.md) | An order is placed by exactly one customer. |
| [customer](../concepts/customer.md) | *cancels* | [order](../concepts/order.md) | Strictly prior to the order cut-off, for an order placed by that customer. |
| [customer](../concepts/customer.md) | *lists* and *tracks* | [order](../concepts/order.md) | Exclusively orders placed by that customer. |
| [customer](../concepts/customer.md) | *requests* | [refund](../concepts/refund.md) | At most one line refund per eligible delivered order line. |
| [merchandiser](../concepts/merchandiser.md) | *lists* | [product](../concepts/product.md) | Across both `on offer` and `withdrawn` statuses. |
| [merchandiser](../concepts/merchandiser.md) | *adds* | [product](../concepts/product.md) | Each product carries one globally unique [product code](../concepts/product-code.md). |
| [merchandiser](../concepts/merchandiser.md) | *sets* | [product price](../concepts/product-price.md) | A product has exactly one current product price at any instant. |
| [merchandiser](../concepts/merchandiser.md) | *withdraws* or *returns* | [product](../concepts/product.md) | Sets offer status to `on offer` or `withdrawn` (accepting reaffirmation of the current status). |
| [product](../concepts/product.md) | *has* | [product price](../concepts/product-price.md) | Exactly one current product price at any instant. |
| [order](../concepts/order.md) | *includes* | [order line](../concepts/order-line.md) | One or more order lines per order; each line belongs to one order. |
| [order line](../concepts/order-line.md) | *requests* a [quantity](../concepts/quantity.md) of | [product](../concepts/product.md) | Exactly one product per line; each product appears at most once per order. |
| [order](../concepts/order.md) | *is paid by* | [payment](../concepts/payment.md) | Exactly one payment per placed order. |
| [payment](../concepts/payment.md) | *is tried by* | [payment attempt](../concepts/payment-attempt.md) | Zero or more attempts per payment. |
| [customer](../concepts/customer.md) | *makes* | [payment attempt](../concepts/payment-attempt.md) | For an order placed by that customer. |
| [payment provider](../concepts/payment-provider.md) | *authorizes* or *declines* | [payment attempt](../concepts/payment-attempt.md) | Exactly one final reply per attempt. |
| [payment provider](../concepts/payment-provider.md) | *captures*, *voids*, or *refunds* | [payment](../concepts/payment.md) | Upon instruction from Billing. |
| [order](../concepts/order.md) | *gives rise to* | [refund](../concepts/refund.md) | Zero or more refunds per order. |
| [refund](../concepts/refund.md) | *is paid from* | [payment](../concepts/payment.md) | Exactly one captured payment per refund. |
| [order](../concepts/order.md) | *is fulfilled by* | [shipment](../concepts/shipment.md) | Exactly one shipment per confirmed order. |
| [shipment](../concepts/shipment.md) | *includes* | [shipment line](../concepts/shipment-line.md) | One shipment line per order line. |
| [shipment line](../concepts/shipment-line.md) | *corresponds to* | [order line](../concepts/order-line.md) | Exactly one order line per shipment line. |
| [picker](../concepts/picker.md) | *views* | [picking list](../use-cases/uc-005-view-the-picking-list.md) | All awaiting-picking shipments at or after cut-off. |
| [picker](../concepts/picker.md) | *states* | [picking result](../concepts/picking-result.md) | At most one recorded picking result per shipment. |
| [picker](../concepts/picker.md) | *hands over* | [shipment](../concepts/shipment.md) | To a [carrier](../concepts/carrier.md) once picked. |
| [picking result](../concepts/picking-result.md) | *states* the [picked quantity](../concepts/shipment-line.md#picked-quantity) of | [shipment line](../concepts/shipment-line.md) | Every shipment line of the shipment, exactly once. |
| [carrier](../concepts/carrier.md) | *lists* | [shipment](../concepts/shipment.md) | `picked` shipments available for collection plus post-dispatch shipments assigned to that carrier. |
| [carrier](../concepts/carrier.md) | *dispatches* | [shipment](../concepts/shipment.md) | Under exactly one permanent [tracking number](../concepts/tracking-number.md) and physical handover timestamp. |
| [carrier](../concepts/carrier.md) | *reports* | [delivery outcome](../concepts/delivery-outcome.md) | At most one delivery outcome for a shipment it dispatched. |
| [delivery outcome](../concepts/delivery-outcome.md) | *concludes* | [shipment](../concepts/shipment.md) | Exactly one dispatched shipment. |

# Categorization schemes

Each scheme partitions all instances of a concept into mutually exclusive, exhaustive categories.

| Concept | Scheme | Categories | Mutability |
| :---- | :---- | :---- | :---- |
| [product](../concepts/product.md) | [selling method](../concepts/product.md#selling-method) | [weighed product](../concepts/weighed-product.md), [unit product](../concepts/unit-product.md) | Permanent |
| [product](../concepts/product.md) | [offer status](../concepts/product.md#offer-status) | `on offer`, `withdrawn` | Reversible by merchandiser |
| [quantity](../concepts/quantity.md) | Measure kind | [weight](../concepts/quantity.md#weight), [piece count](../concepts/quantity.md#piece-count) | Permanent |
| [order](../concepts/order.md) | [stage](../concepts/order.md#stage) | `awaiting payment`, `confirmed`, `finalized`, `dispatched`, `delivered`, `undelivered`, `cancelled` | Forward-only |
| [payment](../concepts/payment.md) | [stage](../concepts/payment.md#stage) | `open`, `authorized`, `captured`, `lapsed`, `closed`, `voided` | Forward-only |
| [payment attempt](../concepts/payment-attempt.md) | [stage](../concepts/payment-attempt.md#stage) | `awaiting reply`, `authorized`, `declined` | Forward-only |
| [shipment](../concepts/shipment.md) | [stage](../concepts/shipment.md#stage) | `awaiting picking`, `picked`, `unfulfillable`, `dispatched`, `delivered`, `delivery failed`, `cancelled` | Forward-only |
| [delivery outcome](../concepts/delivery-outcome.md) | Outcome kind | `delivered` (with delivery time), `failed` (with [failure reason](../concepts/delivery-outcome.md#failure-reason)) | Permanent |
| [refund](../concepts/refund.md) | Refund cause | `delivery refund`, `line refund` (with product code and [refund reason](../concepts/refund.md#refund-reason)) | Permanent |
| [refund](../concepts/refund.md) | [stage](../concepts/refund.md#stage) | `granted`, `paid` | Forward-only |

Stage transitions appear in [Order journey](order-journey.md).

# Stage-bound measures

An order carries multiple distinct monetary measures computed at specific lifecycle stages and holds all applicable calculated measures concurrently.

| Measure family | Member | Input quantities | Established at |
| :---- | :---- | :---- | :---- |
| [line amount](../concepts/line-amount.md) | [exact line amount](../concepts/line-amount.md#exact-line-amount) | Any line quantity | Internal rational pricing step |
| [line amount](../concepts/line-amount.md) | [estimated line amount](../concepts/line-amount.md#estimated-line-amount) | [requested quantity](../concepts/order-line.md#requested-quantity) | Placement (`awaiting payment`) |
| [line amount](../concepts/line-amount.md) | [final line amount](../concepts/line-amount.md#final-line-amount) | [picked quantity](../concepts/shipment-line.md#picked-quantity) | Finalization (`finalized`) |
| [merchandise total](../concepts/merchandise-total.md) | [estimated merchandise total](../concepts/merchandise-total.md#estimated-merchandise-total) | Requested quantities | Placement (`awaiting payment`) |
| [merchandise total](../concepts/merchandise-total.md) | [maximum merchandise total](../concepts/merchandise-total.md#maximum-merchandise-total) | Upper weight limits (weighed lines) and requested piece counts (unit lines) | Placement (`awaiting payment`) |
| [merchandise total](../concepts/merchandise-total.md) | [final merchandise total](../concepts/merchandise-total.md#final-merchandise-total) | Picked quantities | Finalization (`finalized`) |
| [order total](../concepts/order-total.md) | [estimated total](../concepts/order-total.md#estimated-total) | Estimated merchandise total + [delivery fee](../concepts/delivery-fee.md) | Placement (`awaiting payment`) |
| [order total](../concepts/order-total.md) | [maximum total](../concepts/order-total.md#maximum-total) | Maximum merchandise total + delivery fee | Placement (`awaiting payment`) |
| [order total](../concepts/order-total.md) | [final total](../concepts/order-total.md#final-total) | Final merchandise total + delivery fee | Finalization (`finalized`) |

# Whole-part compositions

- [order](../concepts/order.md) comprises one or more [order lines](../concepts/order-line.md), each identified within the order by [product code](../concepts/product-code.md).
- [shipment](../concepts/shipment.md) comprises one or more [shipment lines](../concepts/shipment-line.md), matching the order's lines one-to-one by product code.
- [payment](../concepts/payment.md) comprises zero or more [payment attempts](../concepts/payment-attempt.md).
- [delivery address](../concepts/delivery-address.md) comprises recipient name, street and number, city, and postcode.
- [picking result](../concepts/picking-result.md) comprises one picked quantity entry for every shipment line of its shipment.

# Cross-context term boundaries

An order, its payment, its shipment, and its notification [recipient](../concepts/recipient.md) are distinct `subject` instances maintained by four autonomous bounded contexts and correlated exclusively by [order number](../concepts/order-number.md):

- [Ordering](../contexts/ordering.md) holds [order lines](../concepts/order-line.md) with agreed prices and monetary amounts. [Shipping](../contexts/shipping.md) holds corresponding [shipment lines](../concepts/shipment-line.md) with product code, product name, selling method, requested quantity, and picked quantity.
- Ordering defines [maximum total](../concepts/order-total.md#maximum-total) and [final total](../concepts/order-total.md#final-total). [Billing](../contexts/billing.md) records the corresponding [authorized amount](../concepts/payment.md#authorized-amount), [captured amount](../concepts/payment.md#captured-amount), and [released amount](../concepts/payment.md#released-amount).
- [Notifications](../contexts/notifications.md) maintains a local [recipient](../concepts/recipient.md) per order (`unknown`, `active`, or `of cancelled order`) and composes [notification letters](../concepts/notification-letter.md) from heard events without announcing business events back to other contexts.
- Order cancellation transitions an order to `cancelled`, transitions an awaiting-picking or picked shipment to `cancelled` prior to carrier handover, transitions a payment to `closed` (when `open`), `voided` (when `authorized`), or keeps it `lapsed` (when already `lapsed`), and transitions the Notifications recipient to `of cancelled order`.

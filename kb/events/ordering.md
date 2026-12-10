---
type: Event Catalog
title: "Ordering events"
description: "This catalog specifies the six published business events announced by Ordering: Order Placed, Order Confirmed, Order Cancelled, Order Total Finalized, Order Undelivered, and Refund Granted."
tags: [ordering, event]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T21:47:47Z" }
---

# Common envelope

Every business event announced by [Ordering](../contexts/ordering.md) is a permanent past-tense domain fact carrying:

- Event identifier (unique identifier supporting idempotent consumption, [FR-GEN-008](../requirements/general.md#contexts-and-announcements))
- [order number](../concepts/order-number.md)
- Occurrence timestamp in [Shop time](../concepts/order-cut-off.md#shop-time)

# Events

## Order Placed

**Means:** A customer's order request passed validation and pricing and entered stage `awaiting payment`.

**Announced in:** [UC-001](../use-cases/uc-001-place-an-order.md)

**Carries:** [customer](../concepts/customer.md) identifier; customer e-mail address; [delivery date](../concepts/delivery-date.md); [order cut-off](../concepts/order-cut-off.md); [delivery address](../concepts/delivery-address.md); ordered list of [order lines](../concepts/order-line.md) (each with [product code](../concepts/product-code.md), product name, [selling method](../concepts/product.md#selling-method), [requested quantity](../concepts/order-line.md#requested-quantity), [agreed price](../concepts/order-line.md#agreed-price), and [estimated line amount](../concepts/line-amount.md#estimated-line-amount)); [delivery fee](../concepts/delivery-fee.md); [estimated total](../concepts/order-total.md#estimated-total); [maximum total](../concepts/order-total.md#maximum-total).

**Heard by:** [Billing](../contexts/billing.md) ([BIL-R001](../reactions/billing.md#bil-r001-open-payment), receiving solely order number, customer identifier, maximum total, and order cut-off); [Notifications](../contexts/notifications.md) ([NTF-R001](../reactions/notifications.md#ntf-r001-record-recipient-and-awaiting-payment-letter), [FR-NTF-001](../requirements/notifications.md)).

## Order Confirmed

**Means:** Ordering confirmed the order upon receiving authorization of its maximum total, committing the Shop to fulfillment.

**Announced in:** [ORD-R001](../reactions/ordering.md#ord-r001-confirm-order) (triggered by [Payment Authorized](billing.md#payment-authorized))

**Carries:** [delivery date](../concepts/delivery-date.md); [order cut-off](../concepts/order-cut-off.md); [delivery address](../concepts/delivery-address.md); optional `delivery note` (omitted when absent so consumers remain compatible with events carrying no note); ordered list of lines (each carrying solely [product code](../concepts/product-code.md), product name, [selling method](../concepts/product.md#selling-method), and [requested quantity](../concepts/order-line.md#requested-quantity)).

**Heard by:** [Shipping](../contexts/shipping.md) ([SHP-R001](../reactions/shipping.md#shp-r001-create-shipment)); [Notifications](../contexts/notifications.md) ([NTF-R003](../reactions/notifications.md#ntf-r003-compose-order-confirmed-letter), [FR-NTF-003](../requirements/notifications.md)).

## Order Cancelled

**Means:** The order entered terminal stage `cancelled` at `0.00` customer charge.

**Announced in:** [UC-003](../use-cases/uc-003-cancel-an-order.md) (reason `customer request`); [ORD-R002](../reactions/ordering.md#ord-r002-cancel-lapsed-payment-order) (reason `payment lapsed`); [ORD-R003](../reactions/ordering.md#ord-r003-cancel-unfulfillable-order) (reason `shipment unfulfillable`).

**Carries:** [cancellation reason](../concepts/order.md#cancellation-reason) (`customer request`, `payment lapsed`, or `shipment unfulfillable`).

**Heard by:**

- [Billing](../contexts/billing.md) ([BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation)): receives envelope fields (`event identifier`, `order number`, `occurrence timestamp`) and the cancellation fact.
- [Shipping](../contexts/shipping.md) ([SHP-R002](../reactions/shipping.md#shp-r002-cancel-shipment-before-handover)): receives solely envelope fields (`event identifier`, `order number`, `occurrence timestamp`) and the cancellation fact, keeping payment reasons private to Ordering and Notifications ([FR-SHP-008](../requirements/shipping.md)).
- [Notifications](../contexts/notifications.md) ([NTF-R004](../reactions/notifications.md#ntf-r004-record-cancellation-and-compose-cancelled-letter), [FR-NTF-004](../requirements/notifications.md)): receives envelope fields plus `cancellation reason`.

## Order Total Finalized

**Means:** Ordering computed the final line amounts and final total from picked quantities and moved the order to stage `finalized`.

**Announced in:** [ORD-R004](../reactions/ordering.md#ord-r004-finalize-order-total) (triggered by [Shipment Picked](shipping.md#shipment-picked))

**Carries:** Ordered list of lines (each with [product code](../concepts/product-code.md), [picked quantity](../concepts/shipment-line.md#picked-quantity), and [final line amount](../concepts/line-amount.md#final-line-amount)); [delivery fee](../concepts/delivery-fee.md); [final merchandise total](../concepts/merchandise-total.md#final-merchandise-total); [final total](../concepts/order-total.md#final-total).

**Heard by:** [Billing](../contexts/billing.md) ([BIL-R003](../reactions/billing.md#bil-r003-capture-payment), receiving envelope fields plus `final total`); [Notifications](../contexts/notifications.md) ([NTF-R005](../reactions/notifications.md#ntf-r005-compose-order-total-finalized-letter), [FR-NTF-005](../requirements/notifications.md)).

## Order Undelivered

**Means:** Ordering recorded terminal delivery failure for the order and resolved delivery refund entitlement under [BR-ORD-020](../rules/br-ord-020-refund-on-failed-delivery.md).

**Announced in:** [ORD-R007](../reactions/ordering.md#ord-r007-record-delivery-failure) (triggered by [Delivery Failed](shipping.md#delivery-failed))

**Carries:** [failure reason](../concepts/delivery-outcome.md#failure-reason); refund decision (either granted refund carrying [refund reference](../concepts/refund-reference.md) and positive refund [money amount](../concepts/money-amount.md), or settled at `0.00` refund due).

**Heard by:** [Notifications](../contexts/notifications.md) ([NTF-R008](../reactions/notifications.md#ntf-r008-compose-order-undelivered-letter), [FR-NTF-008](../requirements/notifications.md)).

## Refund Granted

**Means:** Ordering approved a positive refund for the order and recorded it in stage `granted`.

**Announced in:** [ORD-R007](../reactions/ordering.md#ord-r007-record-delivery-failure) (delivery refund when [failure reason](../concepts/delivery-outcome.md#failure-reason) is `parcel lost` or `parcel damaged` and `final total >= 0.01`); [UC-009](../use-cases/uc-009-request-a-line-refund.md) (line refund).

**Carries:** [refund reference](../concepts/refund-reference.md); positive refund [money amount](../concepts/money-amount.md); cause (`delivery refund`, or `line refund` carrying [product code](../concepts/product-code.md) and [refund reason](../concepts/refund.md#refund-reason)).

**Heard by:** [Billing](../contexts/billing.md) ([BIL-R004](../reactions/billing.md#bil-r004-pay-refund), receiving envelope fields, `refund reference`, and refund `money amount`).

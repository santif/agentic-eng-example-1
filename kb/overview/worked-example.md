---
type: Scenario
title: "Worked example"
description: "This scenario walks through one order from placement to line refund with explicit calculated outputs, followed by nine boundary variations."
tags: [ordering, billing, shipping, pricing]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
---

# Overview

Every calculated figure below applies the [business rules](../rules/index.md) to the scenario inputs (catalogue prices, requested quantities, picked quantities, and timestamps).

# Product range

| Product code | Product name | Selling method | Product price |
| :---- | :---- | :---- | :---- |
| `PEAR-CONF` | Conference pears | [weighed product](../concepts/weighed-product.md) | `2.01` per kg |
| `APPL-GALA` | Gala apples | [weighed product](../concepts/weighed-product.md) | `2.01` per kg |
| `OIL-OLIV-1L` | Olive oil, 1 litre | [unit product](../concepts/unit-product.md) | `8.90` per piece |

# Monday 2 March 2026

**10:15 — Order placement ([UC-001](../use-cases/uc-001-place-an-order.md)).** Customer places an order under [request identifier](../concepts/request-identifier.md) `REQ-100` for delivery on Wednesday 4 March 2026.

| Line | Product code | [Requested quantity](../concepts/order-line.md#requested-quantity) | [Agreed price](../concepts/order-line.md#agreed-price) | [Exact line amount](../concepts/line-amount.md#exact-line-amount) | [Estimated line amount](../concepts/line-amount.md#estimated-line-amount) |
| :---- | :---- | :---- | :---- | :---- | :---- |
| 1 | `PEAR-CONF` | `500 g` | `2.01` per kg | `100.5` cents | `1.01` |
| 2 | `APPL-GALA` | `500 g` | `2.01` per kg | `100.5` cents | `1.00` |
| 3 | `OIL-OLIV-1L` | `2 pieces` | `8.90` per piece | `1,780` cents | `17.80` |

- [Estimated merchandise total](../concepts/merchandise-total.md#estimated-merchandise-total): `100.5 + 100.5 + 1,780 = 1,981` cents = **19.81** ([BR-ORD-011](../rules/br-ord-011-merchandise-total.md)). Lines 1 and 2 tie on remainder (`0.5` cents); line 1 receives the allocation cent by order position ([BR-ORD-012](../rules/br-ord-012-line-amounts.md)).
- Minimum order check: `19.81 >= 15.00` — satisfied ([BR-ORD-013](../rules/br-ord-013-minimum-order-value.md)).
- [Delivery fee](../concepts/delivery-fee.md): `19.81 < 40.00` yields **4.90** ([BR-ORD-014](../rules/br-ord-014-delivery-fee.md)).
- [Estimated total](../concepts/order-total.md#estimated-total): `19.81 + 4.90` = **24.71**.
- [Weight tolerance](../concepts/weight-tolerance.md): `10%` of `500 g` = `50 g` per weighed line; upper weight limit = `550 g` ([BR-SHP-003](../rules/br-shp-003-weight-tolerance.md)).
- [Maximum merchandise total](../concepts/merchandise-total.md#maximum-merchandise-total): `110.55 + 110.55 + 1,780 = 2,001.1` cents, rounded half-up to **20.01**.
- [Maximum total](../concepts/order-total.md#maximum-total): `20.01 + 4.90` = **24.91** ([BR-ORD-015](../rules/br-ord-015-maximum-total.md)).
- [Order cut-off](../concepts/order-cut-off.md): Tuesday 3 March 2026, `20:00` Shop time ([BR-ORD-007](../rules/br-ord-007-order-cut-off.md)).

Ordering assigns [order number](../concepts/order-number.md) `O-1001`, records stage `awaiting payment`, and announces [Order Placed](../events/ordering.md#order-placed). Billing runs [BIL-R001](../reactions/billing.md#bil-r001-open-payment) and opens the payment for **24.91**.

**10:17 — Payment attempts ([UC-002](../use-cases/uc-002-pay-for-an-order.md)).** Attempt 1 returns declined (`insufficient funds`); Billing announces [Payment Declined](../events/billing.md#payment-declined) and retains stage `open`. Attempt 2 with a second [payment method](../concepts/payment-method.md) succeeds for **24.91**; Billing records stage `authorized` and announces [Payment Authorized](../events/billing.md#payment-authorized). Ordering runs [ORD-R001](../reactions/ordering.md#ord-r001-confirm-order), transitions `O-1001` to `confirmed`, and announces [Order Confirmed](../events/ordering.md#order-confirmed). Shipping runs [SHP-R001](../reactions/shipping.md#shp-r001-create-shipment) and creates the shipment in stage `awaiting picking`.

**15:00 — Catalogue price update ([UC-012](../use-cases/uc-012-set-a-product-price.md)).** Merchandiser updates `PEAR-CONF` to `2.49` per kg. Order `O-1001` retains its agreed price of `2.01` per kg ([BR-ORD-009](../rules/br-ord-009-agreed-price.md)).

# Tuesday 3 March 2026

**20:00 — Order cut-off reached.** Customer cancellation window closes ([BR-ORD-018](../rules/br-ord-018-customer-cancellation.md)). Shipment `O-1001` enters the picking list ([UC-005](../use-cases/uc-005-view-the-picking-list.md)) showing `550 g` as the upper weight limit for lines 1 and 2.

# Wednesday 4 March 2026

**07:40 — Picking ([UC-006](../use-cases/uc-006-pick-a-shipment.md)).** Gala apple stock is depleted, so the picker records `0 g` for line 2.

| Line | Product code | Requested | [Picked quantity](../concepts/shipment-line.md#picked-quantity) | Exact line amount | [Final line amount](../concepts/line-amount.md#final-line-amount) |
| :---- | :---- | :---- | :---- | :---- | :---- |
| 1 | `PEAR-CONF` | `500 g` | `540 g` | `108.54` cents | `1.09` |
| 2 | `APPL-GALA` | `500 g` | `0 g` | `0` cents | `0.00` |
| 3 | `OIL-OLIV-1L` | `2 pieces` | `2 pieces` | `1,780` cents | `17.80` |

Shipping records stage `picked` and announces [Shipment Picked](../events/shipping.md#shipment-picked). Ordering runs [ORD-R004](../reactions/ordering.md#ord-r004-finalize-order-total):

- [Final merchandise total](../concepts/merchandise-total.md#final-merchandise-total): `108.54 + 0 + 1,780 = 1,888.54` cents, rounded half-up to **18.89**. Line 1 has the largest remainder (`0.54` cents) and receives the allocation cent.
- [Final total](../concepts/order-total.md#final-total): `18.89 + 4.90` = **23.79** ([BR-ORD-016](../rules/br-ord-016-final-total.md)). The delivery fee remains `4.90`.

Ordering transitions `O-1001` to `finalized` and announces [Order Total Finalized](../events/ordering.md#order-total-finalized). Billing runs [BIL-R003](../reactions/billing.md#bil-r003-capture-payment), captures **23.79**, releases **1.12** ([BR-BIL-004](../rules/br-bil-004-captured-amount.md)), transitions payment to `captured`, and announces [Payment Captured](../events/billing.md#payment-captured).

**08:30 — Dispatch ([UC-007](../use-cases/uc-007-dispatch-a-shipment.md)).** Carrier confirms physical handover at `08:30` under [tracking number](../concepts/tracking-number.md) `TRACK-22`. Shipping records stage `dispatched` and announces [Shipment Dispatched](../events/shipping.md#shipment-dispatched). Ordering runs [ORD-R005](../reactions/ordering.md#ord-r005-record-dispatch).

**11:20 — Delivery ([UC-008](../use-cases/uc-008-report-a-delivery-outcome.md)).** Dispatching carrier reports delivery at `11:20` (`08:30 <= 11:20 <= 11:20`, [BR-SHP-013](../rules/br-shp-013-delivery-outcome-timestamp.md)). Shipping records stage `delivered` and announces [Shipment Delivered](../events/shipping.md#shipment-delivered). Ordering runs [ORD-R006](../reactions/ordering.md#ord-r006-record-delivery).

# Thursday 5 March 2026

**09:00 — Line refund ([UC-009](../use-cases/uc-009-request-a-line-refund.md)).** Customer requests a line refund for `PEAR-CONF` with reason `poor quality`. Elapsed time since delivery is `21 hours 40 minutes` (within 48 hours), final line amount is `1.09`, and this request is the first granted line refund for line 1 ([BR-ORD-021](../rules/br-ord-021-line-refund.md)). Ordering assigns [refund reference](../concepts/refund-reference.md) `REF-1`, grants **1.09**, and announces [Refund Granted](../events/ordering.md#refund-granted). Billing runs [BIL-R004](../reactions/billing.md#bil-r004-pay-refund), pays **1.09**, updates [refunded amount](../concepts/payment.md#refunded-amount) to `1.09`, and announces [Payment Refunded](../events/billing.md#payment-refunded). Ordering runs [ORD-R009](../reactions/ordering.md#ord-r009-record-refund-payout) and transitions `REF-1` to `paid`.

# Financial summary

| Item | Amount |
| :---- | :---- |
| Authorized | `24.91` |
| Captured | `23.79` |
| Released | `1.12` |
| Refunded | `1.09` |
| Net customer charge | `22.70` |

# Variations

Each variation modifies one step in the walkthrough above:

| # | Variation | Outcome | Rules |
| :---- | :---- | :---- | :---- |
| 1 | Customer resends `REQ-100` with identical request details at `15:05` after the price increase. | Ordering returns original `O-1001` priced at `2.01` per kg while preserving existing state. | [BR-GEN-001](../rules/br-gen-001-repeated-requests.md) |
| 2 | Order contains exclusively line 1 (`500 g` pears). | Ordering refuses placement: estimated merchandise total `1.01` falls below `15.00`. | [BR-ORD-013](../rules/br-ord-013-minimum-order-value.md) |
| 3 | Customer requests `520 g` of pears. | Ordering refuses placement: `520 g` violates the `50 g` increment. | [BR-ORD-005](../rules/br-ord-005-requested-weight.md) |
| 4 | Both payment attempts are declined and payment stays open until Tuesday `20:00`. | Billing lapses payment ([UC-004](../use-cases/uc-004-lapse-an-unpaid-payment.md)); Ordering cancels `O-1001` with reason `payment lapsed`; customer charge remains `0.00` and Shipping receives only `Order Cancelled`. | [BR-BIL-003](../rules/br-bil-003-lapse-of-unpaid-payments.md), [BR-ORD-019](../rules/br-ord-019-automatic-cancellation.md) |
| 5 | Customer cancels on Tuesday at `19:00`. | Ordering cancels `O-1001` with reason `customer request`; Billing voids `24.91`; Shipping cancels the awaiting-picking shipment. | [BR-ORD-018](../rules/br-ord-018-customer-cancellation.md), [BR-BIL-006](../rules/br-bil-006-payment-of-a-cancelled-order.md), [BR-SHP-012](../rules/br-shp-012-shipment-of-a-cancelled-order.md) |
| 6 | Customer requests cancellation on Tuesday at `20:05`. | Ordering refuses cancellation; `O-1001` remains `confirmed`. | [BR-ORD-018](../rules/br-ord-018-customer-cancellation.md) |
| 7 | Picker records `551 g` of pears. | Shipping refuses the picking result: `551 g` exceeds the `550 g` upper weight limit. | [BR-SHP-004](../rules/br-shp-004-picked-weight.md) |
| 8 | Picker records `0 g` pears, `0 g` apples, and `0 pieces` olive oil. | Shipping marks shipment `unfulfillable` and announces [Shipment Unfulfillable](../events/shipping.md#shipment-unfulfillable); Ordering cancels `O-1001` with reason `shipment unfulfillable`; Billing voids `24.91`. | [BR-SHP-007](../rules/br-shp-007-unfulfillable-shipment.md), [BR-ORD-019](../rules/br-ord-019-automatic-cancellation.md), [BR-BIL-006](../rules/br-bil-006-payment-of-a-cancelled-order.md) |
| 9 | Dispatching carrier reports delivery failed with reason `parcel lost`. | Ordering marks `O-1001` `undelivered`, announces [Order Undelivered](../events/ordering.md#order-undelivered), and grants a delivery refund of `23.79`; Billing pays `23.79`. Reason `recipient absent` settles refund at `0.00`. | [BR-ORD-020](../rules/br-ord-020-refund-on-failed-delivery.md), [BR-BIL-007](../rules/br-bil-007-refund-limit.md) |

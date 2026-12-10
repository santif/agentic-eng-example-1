---
type: Business Rule
title: "BR-ORD-020 Refund on failed delivery"
description: "Failed delivery grants a positive final-total refund for lost or damaged parcels and settles at 0.00 refund for absent recipients or 0.00 final totals."
tags: [ordering, refund, delivery]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-020
x-spec-rule-kind: behavioral
x-spec-rule-scope: cross-context
---

# Statement

Upon receiving [Delivery Failed](../events/shipping.md#delivery-failed) for a dispatched [order](../concepts/order.md), [Ordering](../contexts/ordering.md) must determine a delivery [refund](../concepts/refund.md) according to [failure reason](../concepts/delivery-outcome.md#failure-reason) and [final total](../concepts/order-total.md#final-total):

| Failure reason | Final total | Refund outcome |
| :---- | :---- | :---- |
| `parcel lost` | `>= 0.01` | Grant delivery refund for full [final total](../concepts/order-total.md#final-total) (including [delivery fee](../concepts/delivery-fee.md)); announce `Order Undelivered` and `Refund Granted` |
| `parcel damaged` | `>= 0.01` | Grant delivery refund for full [final total](../concepts/order-total.md#final-total) (including [delivery fee](../concepts/delivery-fee.md)); announce `Order Undelivered` and `Refund Granted` |
| `parcel lost` or `parcel damaged` | `0.00` | Settle at `0.00` refund (customer paid `0.00`); announce exclusively `Order Undelivered` |
| `recipient absent` | Any | Settle at `0.00` refund; announce exclusively `Order Undelivered` |

# Explanation

The Shop absorbs transit loss (`parcel lost`, `parcel damaged`) and returns the full captured final total whenever the customer paid at least `0.01`; the customer bears the loss when delivery fails due to `recipient absent`.

# Examples

| Failure reason | Final total | Granted refund and announced events |
| :---- | :---- | :---- |
| `parcel lost` | `23.79` | Delivery refund `23.79` (`Order Undelivered`, `Refund Granted`) |
| `parcel damaged` | `23.79` | Delivery refund `23.79` (`Order Undelivered`, `Refund Granted`) |
| `parcel lost` | `0.00` | `0.00` (exclusively `Order Undelivered`) |
| `recipient absent` | `23.79` | `0.00` (exclusively `Order Undelivered`) |

# Applies in

[ORD-R007](../reactions/ordering.md#ord-r007-record-delivery-failure)

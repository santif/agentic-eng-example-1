---
type: Business Rule
title: "BR-ORD-021 Line refund"
description: "A delivered line with positive final line amount may be refunded once within 48 hours of delivery."
tags: [ordering, refund, time]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-021
x-spec-rule-kind: behavioral
x-spec-rule-scope: transition
---

# Statement

A line [refund](../concepts/refund.md) may be granted for an [order line](../concepts/order-line.md) at the [customer](../concepts/customer.md)'s request only when all four conditions hold:

- The [order](../concepts/order.md) stands in stage `delivered`.
- Current [Shop time](../concepts/order-cut-off.md#shop-time) lies within 48 elapsed hours starting at delivery (`delivery time <= now <= delivery time + 48 hours`).
- The line's [final line amount](../concepts/line-amount.md#final-line-amount) is strictly positive (`>= 0.01`).
- The request is the first granted line [refund](../concepts/refund.md) for that [product code](../concepts/product-code.md) on this order (prior refused submissions, such as a request made while [Shipment Delivered](../events/shipping.md#shipment-delivered) awaits processing in Ordering, preserve eligibility for a fresh submission within the 48-hour window).

The granted refund equals the line's [final line amount](../concepts/line-amount.md#final-line-amount), covering that merchandise line only.

# Explanation

[Ordering](../contexts/ordering.md) decides automatically upon submission solely from the customer's stated [refund reason](../concepts/refund.md#refund-reason) and the four checks above. The 48-hour elapsed duration starts at the carrier's reported physical delivery timestamp ([BR-SHP-013](br-shp-013-delivery-outcome-timestamp.md)); any exception caused by a carrier reporting delay or internal event-propagation delay between Shipping and Ordering that causes the 48-hour window to pass prior to Ordering reaching stage `delivered` belongs to manual customer support distinct from automated [UC-009](../use-cases/uc-009-request-a-line-refund.md).

# Examples

Order delivered Wednesday at `11:20` with final line amounts `1.09` (line 1), `0.00` (line 2), `17.80` (line 3), and `4.50` (line 4):

| Request | Verdict |
| :---- | :---- |
| Line 1 (`REQ-300`), Wednesday `11:25` while order still stands in `dispatched` | refused (stage requires `delivered`; line 1 stays eligible) |
| Line 1 (`REQ-301`), Thursday `09:00` (order in `delivered`) | granted (`1.09`) |
| Line 1 (`REQ-302`, fresh request identifier), Thursday `10:00` | refused (line already refunded) |
| Line 2 (`REQ-303`), Thursday `09:00` | refused (final line amount equals `0.00`) |
| Line 3 (`REQ-304`), Friday `11:20` | granted (`17.80`; exact 48-hour boundary) |
| Line 4 (`REQ-305`, eligible line with `4.50` final line amount), Friday `11:21` | refused (48-hour window elapsed) |

# Consequences

Because line refunds sum at most to the [final merchandise total](../concepts/merchandise-total.md#final-merchandise-total) and `final merchandise total <= final total`, cumulative line refunds stay within the [captured amount](../concepts/payment.md#captured-amount) ([BR-BIL-007](br-bil-007-refund-limit.md)).

# Enforcement

[Ordering](../contexts/ordering.md) refuses any request violating one of the four conditions, naming the violated condition.

# Applies in

[UC-009](../use-cases/uc-009-request-a-line-refund.md)

---
type: Overview
title: "Business overview"
description: "This overview specifies the domain scope, operational sequence, bounded contexts, participating actors, and assumptions for the Shop."
tags: [ordering, billing, shipping, notifications, general]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T09:45:00Z" }
---

# Domain summary

The Shop is an online greengrocer selling weighed produce and packaged unit goods for scheduled delivery to customer addresses via external carriers.

Two domain mechanisms govern pricing and payment:

- **Post-picking price settlement.** [Weighed products](../concepts/weighed-product.md) are weighed during order preparation. At placement, the Shop computes an [estimated total](../concepts/order-total.md#estimated-total) from [requested quantities](../concepts/order-line.md#requested-quantity) and a [maximum total](../concepts/order-total.md#maximum-total) bounded by the [weight tolerance](../concepts/weight-tolerance.md). After picking, the Shop computes the [final total](../concepts/order-total.md#final-total) from [picked quantities](../concepts/shipment-line.md#picked-quantity).
- **Two-phase payment execution.** Because final weight is measured during picking, the customer initiates authorization attempts for the maximum total strictly prior to the [order cut-off](../concepts/order-cut-off.md); once the [payment provider](../concepts/payment-provider.md) authorizes an attempt, [Billing](../contexts/billing.md) captures the final total after picking completes and releases the difference.

# Operational sequence

1. A [customer](../concepts/customer.md) submits an [order](../concepts/order.md) for a [delivery date](../concepts/delivery-date.md). [Ordering](../contexts/ordering.md) validates, prices, and records the order with its [estimated total](../concepts/order-total.md#estimated-total), [maximum total](../concepts/order-total.md#maximum-total), and [order cut-off](../concepts/order-cut-off.md).
2. The customer initiates payment through [Billing](../contexts/billing.md). The payment provider authorizes the maximum total. Ordering confirms the order and [Shipping](../contexts/shipping.md) creates the [shipment](../concepts/shipment.md).
3. Strictly prior to the order cut-off (`20:00` in [Shop time](../concepts/order-cut-off.md#shop-time) on the preceding calendar day), the customer may cancel the order at `0.00` charge. At or after the cut-off, every open payment whose prior attempts all settled as declined and that stays open for payment lapses, causing Ordering to cancel the order; any attempt initiated strictly prior to the cut-off settles upon receiving its provider reply.
4. At or after the cut-off, a [picker](../concepts/picker.md) prepares the shipment and records the [picking result](../concepts/picking-result.md). Depleted stock receives a picked quantity of `0`.
5. Ordering calculates the final total from picked quantities. Billing captures that amount from the authorization and releases the remainder.
6. A [carrier](../concepts/carrier.md) collects the shipment under a permanent [tracking number](../concepts/tracking-number.md), reports the physical handover time, and later reports the [delivery outcome](../concepts/delivery-outcome.md).
7. Ordering grants a full [delivery refund](../concepts/refund.md) for lost or damaged parcels whose final total is at least `0.01`, and grants a [line refund](../concepts/refund.md) for an eligible delivered line requested within 48 hours of delivery.

See [Worked example](worked-example.md) for concrete calculations.

# Bounded contexts

Four autonomous bounded contexts divide operational responsibility:

| Context | Owns | Boundary focus |
| :---- | :---- | :---- |
| [Ordering](../contexts/ordering.md) | Product range, order agreement, pricing calculations, order lifecycle, refund decisions, customer order view. | Commercial agreement, pricing, and customer tracking. |
| [Billing](../contexts/billing.md) | Payment authorization, capture, voiding, refund payouts, payment provider reconciliation. | Monetary execution and provider integration. |
| [Shipping](../contexts/shipping.md) | Picking readiness, picking validation, dispatch tracking, delivery outcome recording. | Physical fulfillment and carrier logistics. |
| [Notifications](../contexts/notifications.md) | Customer recipient state, notification eligibility, and customer e-mail letter composition. | Event-driven customer communication. |

Each context decides exclusively from its own stored records and received [business events](../events/index.md). Cross-context coordination occurs exclusively through asynchronous event announcements (see [Order journey](order-journey.md)).

# Participating actors

| Actor | Classification | Responsibilities |
| :---- | :---- | :---- |
| [customer](../concepts/customer.md) | Person (`role`) | Browses the offered catalogue; places, pays for, cancels, lists, and tracks orders; requests line refunds. |
| [merchandiser](../concepts/merchandiser.md) | Staff (`role`) | Lists catalogue products, adds products, sets product prices, and changes product offer status. |
| [picker](../concepts/picker.md) | Staff (`role`) | Views the picking list, weighs or counts items, and records picking results. |
| [carrier](../concepts/carrier.md) | External company (`role`) | Lists picked shipments available for collection and post-dispatch shipments assigned to that carrier, confirms parcel collection with a tracking number and handover timestamp, and reports delivery outcomes for shipments it dispatched. |
| [payment provider](../concepts/payment-provider.md) | External company (`role`) | Executes payment authorizations, captures, voids, and refund payouts. |
| Clock (Shop time) | Time trigger | Triggers cut-off transitions for open payments and picking eligibility. |

# Included scope

All capabilities specified in [use cases](../use-cases/index.md), [reactions](../reactions/index.md), and [requirements](../requirements/index.md): product range maintenance, order placement, payment authorization and capture, customer and automatic cancellation, picking, dispatch, delivery reporting, refunds, order tracking, and customer notifications.

# Future extension boundaries

The following capabilities are deferred to future extensions of this model:

- Pre-picking inventory accounting and stock reservations (stock depletion is observed during picking).
- Server-persisted shopping carts and draft orders (each order request arrives ready for placement).
- Customer registration and authentication mechanics (actor requests arrive pre-authenticated).
- In-place order edits (changes occur by cancelling strictly prior to cut-off and placing a replacement order).
- Product substitutions during picking.
- Delivery time slots, geographic delivery zones, and daily delivery capacity limits.
- Multi-parcel or multi-carrier fulfillment per order (each confirmed order has one shipment and one tracking number).
- Second delivery attempts and physical goods returns.
- Promotions, vouchers, taxes, and multi-currency pricing.
- Provider authorization expiry (authorizations stay valid until capture or void).
- Manual staff exception procedures for rule-refused captures, rule-refused refunds, or post-dispatch cancellations.

# Operational assumptions

- Every calendar date and timestamp uses [Shop time](../concepts/order-cut-off.md#shop-time), and each bounded context evaluates the [order cut-off](../concepts/order-cut-off.md) locally using its own clock.
- Every monetary value uses a single currency denominated in whole cents.
- The payment provider supports status inquiry by permanent instruction identifier and guarantees single execution per instruction identifier.
- Carrier systems may deliver duplicate or delayed notifications.

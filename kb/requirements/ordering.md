---
type: Requirement Set
title: "Ordering requirements"
description: "This requirement set specifies the functional requirements for product range management, order placement, pricing, cancellation, refunds, and order tracking."
tags: [ordering, requirement]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T21:47:47Z" }
---

# Requirements

| Id | The system must | Use cases / Reactions | Rules |
| :---- | :---- | :---- | :---- |
| FR-ORD-001 | enable a merchandiser to add products, set product prices, and switch product offer status between `on offer` and `withdrawn` | [UC-011](../use-cases/uc-011-add-a-product.md), [UC-012](../use-cases/uc-012-set-a-product-price.md), [UC-013](../use-cases/uc-013-change-product-offer-status.md) | [BR-ORD-001](../rules/br-ord-001-positive-product-price.md), [BR-ORD-023](../rules/br-ord-023-product-code-and-name.md), [BR-ORD-024](../rules/br-ord-024-selling-method-permanence.md), [BR-ORD-025](../rules/br-ord-025-product-code-catalogue-registry.md) |
| FR-ORD-002 | enable a customer to place an order specifying delivery date, delivery address, optional delivery note, and requested quantities per product | [UC-001](../use-cases/uc-001-place-an-order.md) | [BR-ORD-002](../rules/br-ord-002-at-least-one-order-line.md) to [BR-ORD-008](../rules/br-ord-008-placement-before-cut-off.md), [BR-ORD-022](../rules/br-ord-022-delivery-address-completeness.md), [BR-ORD-026](../rules/br-ord-026-quantity-measure-match.md), [BR-ORD-027](../rules/br-ord-027-delivery-note-form.md) |
| FR-ORD-003 | refuse any order request violating content rules while returning every detected violation together and preserving state | [UC-001](../use-cases/uc-001-place-an-order.md) | [BR-ORD-002](../rules/br-ord-002-at-least-one-order-line.md) to [BR-ORD-008](../rules/br-ord-008-placement-before-cut-off.md), [BR-ORD-013](../rules/br-ord-013-minimum-order-value.md), [BR-ORD-022](../rules/br-ord-022-delivery-address-completeness.md), [BR-ORD-026](../rules/br-ord-026-quantity-measure-match.md), [BR-ORD-027](../rules/br-ord-027-delivery-note-form.md) |
| FR-ORD-004 | lock each line's agreed price at placement and retain agreed prices throughout the order lifecycle | [UC-001](../use-cases/uc-001-place-an-order.md) | [BR-ORD-009](../rules/br-ord-009-agreed-price.md) to [BR-ORD-012](../rules/br-ord-012-line-amounts.md) |
| FR-ORD-005 | return order number, per-line agreed prices and estimated line amounts, delivery fee, estimated total, maximum total, order cut-off, and any supplied delivery note to the customer upon placement prior to payment | [UC-001](../use-cases/uc-001-place-an-order.md) | [BR-ORD-007](../rules/br-ord-007-order-cut-off.md), [BR-ORD-012](../rules/br-ord-012-line-amounts.md), [BR-ORD-014](../rules/br-ord-014-delivery-fee.md), [BR-ORD-015](../rules/br-ord-015-maximum-total.md) |
| FR-ORD-006 | confirm an awaiting-payment order upon receiving [Payment Authorized](../events/billing.md#payment-authorized) | [ORD-R001](../reactions/ordering.md#ord-r001-confirm-order) | [BR-ORD-017](../rules/br-ord-017-confirmation.md) |
| FR-ORD-007 | allow customer cancellation strictly prior to order cut-off and refuse cancellation at or after cut-off | [UC-003](../use-cases/uc-003-cancel-an-order.md) | [BR-ORD-018](../rules/br-ord-018-customer-cancellation.md) |
| FR-ORD-008 | cancel an order automatically when payment lapses or when shipment picking proves unfulfillable | [ORD-R002](../reactions/ordering.md#ord-r002-cancel-lapsed-payment-order), [ORD-R003](../reactions/ordering.md#ord-r003-cancel-unfulfillable-order) | [BR-ORD-019](../rules/br-ord-019-automatic-cancellation.md) |
| FR-ORD-009 | calculate final line amounts, final merchandise total, and final total from picked quantities and agreed prices | [ORD-R004](../reactions/ordering.md#ord-r004-finalize-order-total) | [BR-ORD-009](../rules/br-ord-009-agreed-price.md) to [BR-ORD-012](../rules/br-ord-012-line-amounts.md), [BR-ORD-016](../rules/br-ord-016-final-total.md) |
| FR-ORD-010 | determine failed-delivery refund entitlement from failure reason and final total and announce [Order Undelivered](../events/ordering.md#order-undelivered) | [ORD-R007](../reactions/ordering.md#ord-r007-record-delivery-failure) | [BR-ORD-020](../rules/br-ord-020-refund-on-failed-delivery.md) |
| FR-ORD-011 | grant an automated line refund for an eligible delivered line requested within 48 hours of delivery | [UC-009](../use-cases/uc-009-request-a-line-refund.md) | [BR-ORD-021](../rules/br-ord-021-line-refund.md) |
| FR-ORD-012 | provide each customer a consolidated view of their order (including any supplied delivery note), lines, totals, payment status, shipment status, refunds, and event history | [UC-010](../use-cases/uc-010-track-an-order.md), [ORD-R008](../reactions/ordering.md#ord-r008-record-billing-fact), [ORD-R009](../reactions/ordering.md#ord-r009-record-refund-payout) | [BR-GEN-002](../rules/br-gen-002-own-orders-only.md) |

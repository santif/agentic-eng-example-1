---
type: Use Case
title: "UC-004 Lapse an open payment"
description: "At or after order cut-off, Billing lapses open payments whose attempts are settled, triggering order cancellation."
tags: [billing, scheduled-action, payment, time]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T12:05:00-03:00" }
x-spec-id: UC-004
x-spec-operation-kind: scheduled-action
x-spec-trigger: time
x-spec-validation-mode: short-circuit
---

# Goal

Terminate every `open` [payment](../concepts/payment.md) awaiting payment once its [order cut-off](../concepts/order-cut-off.md) has passed so the corresponding [order](../concepts/order.md) transitions to `cancelled`.

# Actors and context

- Trigger source: [Shop time](../concepts/order-cut-off.md#shop-time) reaching or exceeding [order cut-off](../concepts/order-cut-off.md)
- External counterparty: [payment provider](../concepts/payment-provider.md) (status inquiry for active attempts)
- Owning context: [Billing](../contexts/billing.md)

# Trigger

Current [Shop time](../concepts/order-cut-off.md#shop-time) satisfies `now >= order cut-off` for an open [payment](../concepts/payment.md).

# Required inputs

- Reference inputs: current [Shop time](../concepts/order-cut-off.md#shop-time); stored [payment](../concepts/payment.md) records in stage `open` satisfying `now >= order cut-off`; [payment provider](../concepts/payment-provider.md) status-inquiry operation (for reconciling any attempt in `awaiting reply`).

# Preconditions

Target [payment](../concepts/payment.md) exists in [Billing](../contexts/billing.md).

# Main success scenario

1. Billing verifies that the [payment](../concepts/payment.md) stands in stage `open`, `now >=` [order cut-off](../concepts/order-cut-off.md), the payment awaits payment (distinct from holding a pending order cancellation), and every prior [payment attempt](../concepts/payment-attempt.md) has settled as `declined` ([BR-BIL-003](../rules/br-bil-003-lapse-of-unpaid-payments.md)).
2. Billing transitions the payment to terminal stage `lapsed`.
3. Billing announces [Payment Lapsed](../events/billing.md#payment-lapsed).

# Extensions

- **1a. An attempt stands in `awaiting reply` at cut-off on an open payment awaiting payment (distinct from holding a pending cancellation).** Billing defers lapse until that attempt settles via provider status inquiry (or, on `404 instruction-unknown`, after `now >= valid_until + clock_skew_margin` per [ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)):
  - On `authorized` (even when settled after `order cut-off`, because the attempt was initiated strictly prior to cut-off and no cancellation is pending): Billing transitions the attempt and payment to `authorized` and announces [Payment Authorized](../events/billing.md#payment-authorized).
  - On `declined` (including post-`valid_until + clock_skew_margin` `404` settled as `"provider unavailable"`): Billing transitions the attempt to `declined`, announces [Payment Declined](../events/billing.md#payment-declined), and proceeds to step 2 (transitioning to `lapsed` and announcing [Payment Lapsed](../events/billing.md#payment-lapsed)).
- **1b. Payment holds a pending cancellation from [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation), stands in `authorized`, `captured`, `lapsed`, `closed`, or `voided`, or `now < order cut-off`.** Billing preserves the payment intact in `UC-004` (pending-cancellation settlement is owned exclusively by [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation) under [BR-BIL-006](../rules/br-bil-006-payment-of-a-cancelled-order.md)).

# Refusal outcomes

Scheduled actions apply solely to qualifying open payments; every other payment preserves its current state.

# What happens next

| Trigger event | Consumer | Reaction / Action | Announces |
| :---- | :---- | :---- | :---- |
| [Payment Lapsed](../events/billing.md#payment-lapsed) | [Ordering](../contexts/ordering.md) | [ORD-R002](../reactions/ordering.md#ord-r002-cancel-lapsed-payment-order): cancels order with reason `payment lapsed` | [Order Cancelled](../events/ordering.md#order-cancelled) |
| [Order Cancelled](../events/ordering.md#order-cancelled) | [Billing](../contexts/billing.md) | [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation): observes terminal stage `lapsed`; preserves state | — |
| [Order Cancelled](../events/ordering.md#order-cancelled) | [Shipping](../contexts/shipping.md) | [SHP-R002](../reactions/shipping.md#shp-r002-cancel-shipment-before-handover): observes order cancelled prior to confirmation; preserves state | — |
| [Order Cancelled](../events/ordering.md#order-cancelled) | Notifications | Sends cancellation notice with reason `payment lapsed` ([FR-NTF-004](../requirements/notifications.md)) | — |

# Rules applied

[BR-BIL-003](../rules/br-bil-003-lapse-of-unpaid-payments.md)

# Downstream rules

[BR-ORD-019](../rules/br-ord-019-automatic-cancellation.md) · [BR-BIL-006](../rules/br-bil-006-payment-of-a-cancelled-order.md) · [BR-SHP-012](../rules/br-shp-012-shipment-of-a-cancelled-order.md)

# Requirements

[FR-BIL-005](../requirements/billing.md)

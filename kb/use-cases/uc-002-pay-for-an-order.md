---
type: Use Case
title: "UC-002 Pay for an order"
description: "Customer authorizes the maximum total on a nominated payment method."
tags: [billing, command, payment]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T12:05:00-03:00" }
x-spec-id: UC-002
x-spec-operation-kind: command
x-spec-trigger: actor
x-spec-validation-mode: short-circuit
---

# Goal

A [customer](../concepts/customer.md) authorizes the [maximum total](../concepts/order-total.md#maximum-total) of an [order](../concepts/order.md) on a nominated [payment method](../concepts/payment-method.md) so the order advances to confirmation.

# Actors and context

- Primary actor: [customer](../concepts/customer.md)
- External counterparty: [payment provider](../concepts/payment-provider.md)
- Owning context: [Billing](../contexts/billing.md)

# Trigger

The [customer](../concepts/customer.md) submits a payment request specifying [request identifier](../concepts/request-identifier.md), [order number](../concepts/order-number.md), and [payment method](../concepts/payment-method.md).

# Required inputs

- Trigger inputs: authenticated [customer](../concepts/customer.md) identifier, [request identifier](../concepts/request-identifier.md), [order number](../concepts/order-number.md), [payment method](../concepts/payment-method.md).
- Reference inputs: current [Shop time](../concepts/order-cut-off.md#shop-time); stored [payment](../concepts/payment.md) record; recorded prior requests for this requester; [payment provider](../concepts/payment-provider.md) authorization and status-inquiry operations.

# Preconditions

The [customer](../concepts/customer.md) is authenticated ([FR-GEN-001](../requirements/general.md#requesters)). The success path requires [BIL-R001](../reactions/billing.md#bil-r001-open-payment) to have opened the payment; requests arriving prior to opening follow extension 2a.

# Main success scenario

1. Billing verifies [request identifier](../concepts/request-identifier.md) idempotence ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md)).
2. Billing verifies that the submitted [order number](../concepts/order-number.md) identifies a stored [payment](../concepts/payment.md) belonging to this [customer](../concepts/customer.md) ([BR-GEN-002](../rules/br-gen-002-own-orders-only.md)), stage `open` (awaiting payment), every prior attempt settled as `declined`, and `now <` [order cut-off](../concepts/order-cut-off.md) ([BR-BIL-002](../rules/br-bil-002-payment-attempt-window.md)).
3. Billing records a new [payment attempt](../concepts/payment-attempt.md) in stage `awaiting reply` under a permanent instruction identifier and instructs the [payment provider](../concepts/payment-provider.md) to authorize the payment's exact [maximum total](../concepts/order-total.md#maximum-total) ([BR-BIL-001](../rules/br-bil-001-authorized-amount.md)).
4. The payment provider returns `authorized`.
5. Billing transitions the attempt to `authorized` and the payment to `authorized` with its [authorized amount](../concepts/payment.md#authorized-amount).
6. Billing returns authorization confirmation synchronously to the customer and announces [Payment Authorized](../events/billing.md#payment-authorized).

# Extensions

- **1a. Repeated request with identical request details.** Billing returns the current recorded status of that single attempt (`processing` while awaiting provider reply, or `authorized`/`declined` once settled) while preserving state and consulting solely that attempt's single provider instruction ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md)).
- **1b. Request identifier reused with conflicting request details.** Billing refuses with a request-identifier conflict while preserving state.
- **2a. Order number awaits opening in Billing or belongs to another customer.** Billing returns a retryable payment-pending refusal (uniform across every order number distinct from this customer's stored payments under [BR-GEN-002](../rules/br-gen-002-own-orders-only.md)), preserving state and leaving the submitted `request identifier` available for retry once `BIL-R001` opens the payment.
- **2b. Payment stands in a closed, authorized, captured, lapsed, or voided stage, an attempt stands in `awaiting reply`, or `now >= order cut-off`.** Billing decides locally inside Billing and returns the refusal naming the violated guard while preserving state.
- **4a. Payment provider returns `declined` with [decline reason](../concepts/payment-attempt.md#decline-reason).** Billing transitions the attempt to `declined`, keeps the payment in stage `open`, returns the decline reason to the customer, and announces [Payment Declined](../events/billing.md#payment-declined).
- **4b. Payment provider reply times out (`Unknown` / `Pending`).** Billing keeps the attempt in stage `awaiting reply`, returns `processing` (`202`) to the customer, and reconciles that exact instruction identifier via provider status inquiry until one final reply arrives ([BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)). A single settlement transition then runs according to current payment state: when a pending cancellation exists, [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation) owns settlement exclusively (`closed` with `—` on `declined`, or `authorized` then `voided` on `authorized`); when the payment awaits payment at or after cut-off, [UC-004](uc-004-lapse-an-unpaid-payment.md) extension 1a settles it (`authorized`, or `Payment Declined` followed by `lapsed`); when the payment awaits payment strictly prior to cut-off, `UC-002` completes step 5 or extension 4a.
- **4c. Payment provider is unavailable (`503` / transport error) or returns a non-retryable client/conflict response.**
  - On `503` / transport error: Billing keeps the recorded attempt in stage `awaiting reply` (carrying `valid_until = min(initiated_at + provider_request_ttl, order cut-off)`) and returns `processing` (`202`). Reconciliation queries the provider by instruction identifier ([ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)): on `404 instruction-unknown`, Billing re-issues the identical authorization instruction while `now < valid_until` and no cancellation is pending; once `now >= valid_until + clock_skew_margin`, a final inquiry returning `404` closes the attempt immediately as `declined` (`"provider unavailable"`) without waiting for `order cut-off` (keeping the payment `open` if `now < order cut-off`, lapsing under [UC-004](uc-004-lapse-an-unpaid-payment.md) if `now >= order cut-off`, or closing under [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation) if cancellation is pending). If that final inquiry observes `authorized`, `BIL-R002` voids **only** when cancellation is pending; otherwise [UC-004](uc-004-lapse-an-unpaid-payment.md) extension 1a or step 5 confirms the authorization.
  - On `400`, `401`, or `422`: Billing closes the attempt as `declined`, records a `provider-instruction-failed` escalation, and returns the declined status (or applies pending cancellation/lapse if applicable).
  - On `409 instruction-conflict`: Billing records a `provider-instruction-conflict` escalation and first queries `GET /instructions/{identifier}` to observe and reconcile the provider's real state before taking any transition.

# Refusal outcomes

| Refusal outcome | Triggering rule | State impact | Output events |
| :---- | :---- | :---- | :---- |
| Request identifier conflict | [BR-GEN-001](../rules/br-gen-001-repeated-requests.md) | Preserved | — |
| Payment pending or uniform order-ownership refusal (retryable; request identifier stays available) | [BR-GEN-002](../rules/br-gen-002-own-orders-only.md) | Preserved | — |
| Payment closed to new attempts (current stage named) | [BR-BIL-002](../rules/br-bil-002-payment-attempt-window.md) | Preserved | — |
| Prior payment attempt awaiting reply | [BR-BIL-002](../rules/br-bil-002-payment-attempt-window.md) | Preserved | — |
| Order cut-off reached | [BR-BIL-002](../rules/br-bil-002-payment-attempt-window.md) | Preserved | — |

# What happens next

| Trigger event | Consumer | Reaction / Action | Announces |
| :---- | :---- | :---- | :---- |
| [Payment Authorized](../events/billing.md#payment-authorized) | [Ordering](../contexts/ordering.md) | [ORD-R001](../reactions/ordering.md#ord-r001-confirm-order): confirms awaiting-payment order | [Order Confirmed](../events/ordering.md#order-confirmed) |
| [Order Confirmed](../events/ordering.md#order-confirmed) | [Shipping](../contexts/shipping.md) | [SHP-R001](../reactions/shipping.md#shp-r001-create-shipment): creates shipment in `awaiting picking` | — |
| [Order Confirmed](../events/ordering.md#order-confirmed) | Notifications | Sends confirmation notice ([FR-NTF-003](../requirements/notifications.md)) | — |
| [Payment Declined](../events/billing.md#payment-declined) | [Ordering](../contexts/ordering.md) | [ORD-R008](../reactions/ordering.md#ord-r008-record-billing-fact): records decline in customer view | — |
| [Payment Declined](../events/billing.md#payment-declined) | Notifications | Sends decline notice with retained cut-off ([FR-NTF-002](../requirements/notifications.md)) | — |

# Rules applied

[BR-BIL-001](../rules/br-bil-001-authorized-amount.md) · [BR-BIL-002](../rules/br-bil-002-payment-attempt-window.md) · [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md) · [BR-GEN-001](../rules/br-gen-001-repeated-requests.md) · [BR-GEN-002](../rules/br-gen-002-own-orders-only.md)

# Downstream rules

[BR-ORD-017](../rules/br-ord-017-confirmation.md) · [BR-SHP-001](../rules/br-shp-001-one-shipment-per-confirmed-order.md)

# Requirements

[FR-BIL-002](../requirements/billing.md) · [FR-BIL-003](../requirements/billing.md) · [FR-BIL-004](../requirements/billing.md) · [FR-BIL-009](../requirements/billing.md) · [FR-GEN-001](../requirements/general.md#requesters) · [FR-GEN-002](../requirements/general.md#requesters) · [FR-GEN-003](../requirements/general.md#requesters) · [FR-GEN-010](../requirements/general.md#contexts-and-announcements)

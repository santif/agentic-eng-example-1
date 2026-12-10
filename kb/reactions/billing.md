---
type: Reaction Catalog
title: "Billing reactions"
description: "This catalog specifies the four asynchronous event reactions owned by Billing, covering BIL-R001 through BIL-R004."
tags: [billing, reaction]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T12:36:00-03:00" }
---

# Overview

Billing executes four decision reactions (`BIL-R001` through `BIL-R004`). Every reaction handles each distinct event identifier once ([FR-GEN-008](../requirements/general.md#contexts-and-announcements)), receives and applies Ordering events per order number in emission order ([FR-GEN-011](../requirements/general.md#contexts-and-announcements)), and reconciles every timed-out instruction with the [payment provider](../concepts/payment-provider.md) by permanent instruction identifier ([BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md), [FR-BIL-004](../requirements/billing.md)).

# Reactions

## BIL-R001 Open payment

- **Trigger event:** [Order Placed](../events/ordering.md#order-placed)
- **Target subject:** [payment](../concepts/payment.md)
- **Required inputs:** Optional stored payment record matching [order number](../concepts/order-number.md); [customer](../concepts/customer.md) identifier, [maximum total](../concepts/order-total.md#maximum-total), and [order cut-off](../concepts/order-cut-off.md) from event.
- **Stage behavior:**

| Current payment state | Action | Output events |
| :---- | :---- | :---- |
| Initial | Create payment in stage `open` (awaiting attempts) storing order number, customer identifier, maximum total, and order cut-off. | — |
| Any existing stage (`open`, `authorized`, `capture failed`, `void failed`, `captured`, `lapsed`, `closed`, `voided`) | Preserve existing payment (repeated delivery). | — |

- **Rules applied:** [BR-BIL-001](../rules/br-bil-001-authorized-amount.md)
- **Requirements:** [FR-BIL-001](../requirements/billing.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-011](../requirements/general.md#contexts-and-announcements)
- **Idempotence:** Repeated `Order Placed` events preserve existing payment records.

## BIL-R002 Handle order cancellation

- **Trigger event:** [Order Cancelled](../events/ordering.md#order-cancelled)
- **Target subject:** [payment](../concepts/payment.md)
- **Required inputs:** Stored payment record matching [order number](../concepts/order-number.md); [payment provider](../concepts/payment-provider.md) void and status-inquiry operations; current [Shop time](../concepts/order-cut-off.md#shop-time).
- **Stage behavior:**

| Current payment state | Action | Output events |
| :---- | :---- | :---- |
| `open` (awaiting attempts) | Transition to terminal stage `closed`. | — |
| `open` (attempt awaiting reply) | Record pending cancellation on the payment and take exclusive ownership of settling the active attempt via provider status inquiry (taking precedence over [UC-004](../use-cases/uc-004-lapse-an-unpaid-payment.md)). On `declined` (even at or after cut-off), transition attempt to `declined` and payment to `closed` announcing `—`; on `authorized`, transition attempt and payment to `authorized` (announcing `Payment Authorized`), then immediately instruct the provider to void the full [authorized amount](../concepts/payment.md#authorized-amount) under permanent void instruction identifier (`VOID-<order>`, reconciling via status inquiry on timeout). Upon void settlement, transition to `voided` (announcing `Payment Voided`); upon permanent provider refusal (`declined`, `400`, `401`, `422` per [ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)), transition to `void failed` (`unsettled = false`), halt automatic retries, and record a `provider-instruction-failed` escalation. | [Payment Authorized](../events/billing.md#payment-authorized) then [Payment Voided](../events/billing.md#payment-voided) when attempt authorized and void settles; [Payment Authorized](../events/billing.md#payment-authorized) only when void fails permanently; — when declined |
| `open` (attempt awaiting reply with pending cancellation) | Preserve pending cancellation while ongoing provider status inquiry completes settlement (repeated delivery). | — |
| `authorized` (awaiting capture) | Instruct payment provider to void full [authorized amount](../concepts/payment.md#authorized-amount) under permanent void instruction identifier (`VOID-<order>`, reconciling via status inquiry on timeout); upon settlement, record [released amount](../concepts/payment.md#released-amount) and transition to terminal stage `voided`. Upon permanent provider refusal (`declined`, `400`, `401`, `422` per [ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)), transition to `void failed` (`unsettled = false`), halt automatic retries, and record a `provider-instruction-failed` escalation. | [Payment Voided](../events/billing.md#payment-voided) on settlement; — on permanent refusal |
| `void failed` | Preserve escalated stage `void failed` (repeated delivery; manual intervention owns recovery). | — |
| `lapsed`, `closed`, `voided` | Preserve existing terminal stage (when [UC-004](../use-cases/uc-004-lapse-an-unpaid-payment.md) transitioned an open payment to `lapsed` prior to `Order Cancelled` arrival, `lapsed` and `closed` produce identical `0.00` customer settlement). | — |
| `authorized` (capture in progress), `capture failed`, `captured` (contingency) | Preserve existing stage and record a `cancelled-after-capture` escalation to manual staff operations. | — |

- **Rules applied:** [BR-BIL-006](../rules/br-bil-006-payment-of-a-cancelled-order.md), [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)
- **Requirements:** [FR-BIL-004](../requirements/billing.md), [FR-BIL-007](../requirements/billing.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-009](../requirements/general.md#contexts-and-announcements), [FR-GEN-011](../requirements/general.md#contexts-and-announcements)
- **Idempotence:** Repeated `Order Cancelled` events preserve terminal stage and execute at most one provider void instruction.

## BIL-R003 Capture payment

- **Trigger event:** [Order Total Finalized](../events/ordering.md#order-total-finalized)
- **Target subject:** [payment](../concepts/payment.md)
- **Required inputs:** Stored payment record matching [order number](../concepts/order-number.md); [final total](../concepts/order-total.md#final-total) from event; [payment provider](../concepts/payment-provider.md) capture, void, refund, and status-inquiry operations; current [Shop time](../concepts/order-cut-off.md#shop-time).
- **Stage behavior:**

| Current payment stage and condition | Action | Output events |
| :---- | :---- | :---- |
| `authorized` (awaiting capture), `0.01 <= final total <= authorized amount` | Commit local state `authorized` (capture in progress) recording target `final total` and permanent capture instruction identifier (`CAP-<order>`), then submit `capture` of `final total` (which atomically releases `authorized amount - final total` at the provider, reconciling via status inquiry on timeout). Upon provider settlement, record [captured amount](../concepts/payment.md#captured-amount) and [released amount](../concepts/payment.md#released-amount), transition to `captured`, move held refunds to pending refund payouts, and initiate provider payout independently per [refund reference](../concepts/refund-reference.md) within the captured balance (reconciling each via status inquiry on timeout). Upon permanent provider refusal (`declined`, `400`, `401`, `422` per [ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)), transition to `capture failed` (`unsettled = false`), preserve any held refunds without payout, halt automatic retries, and record a `provider-instruction-failed` escalation. | [Payment Captured](../events/billing.md#payment-captured) (plus one [Payment Refunded](../events/billing.md#payment-refunded) per settled held refund) on settlement; — on permanent refusal |
| `authorized` (awaiting capture), `final total = 0.00` | Commit local state `authorized` (capture in progress) recording permanent void instruction identifier (`VOID-<order>`), then submit `void` to release the full `authorized amount` (reconciling via status inquiry on timeout). Upon provider settlement, record `captured amount = 0.00` and `released amount = authorized amount`, and transition to `captured`. Upon permanent provider refusal (`declined`, `400`, `401`, `422` per [ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)), transition to `capture failed` (`unsettled = false`), halt automatic retries, and record a `provider-instruction-failed` escalation. | [Payment Captured](../events/billing.md#payment-captured) (`0.00` captured, full amount released) on settlement; — on permanent refusal |
| `authorized` (awaiting capture), `final total > authorized amount` | Refuse capture ([BR-BIL-005](../rules/br-bil-005-capture-within-authorization.md)); preserve stage `authorized` and escalate to manual staff operations. | — |
| `authorized` (capture in progress) | Preserve pending capture instruction while ongoing provider status inquiry settles capture (repeated delivery). | — |
| `capture failed` | Preserve escalated stage `capture failed` (repeated delivery; manual intervention owns recovery). | — |
| `captured` | Preserve existing capture (repeated delivery; any pending refund payouts continue provider status-inquiry reconciliation independently by [refund reference](../concepts/refund-reference.md) under [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)). | — |
| `open`, `void failed`, `lapsed`, `closed`, `voided` (contingency) | Preserve existing stage. | — |

- **Rules applied:** [BR-BIL-004](../rules/br-bil-004-captured-amount.md), [BR-BIL-005](../rules/br-bil-005-capture-within-authorization.md), [BR-BIL-007](../rules/br-bil-007-refund-limit.md), [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)
- **Requirements:** [FR-BIL-004](../requirements/billing.md), [FR-BIL-006](../requirements/billing.md), [FR-BIL-008](../requirements/billing.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-011](../requirements/general.md#contexts-and-announcements)
- **Idempotence:** Handling each distinct event identifier once and recording a durable capture instruction prior to provider settlement guarantees a single capture per `Order Total Finalized` while allowing subsequent `Refund Granted` events from Ordering to be held during provider latency; each held or pending refund payout reconciles independently by its [refund reference](../concepts/refund-reference.md) via provider status inquiry until settled.

## BIL-R004 Pay refund

- **Trigger event:** [Refund Granted](../events/ordering.md#refund-granted)
- **Target subject:** [payment](../concepts/payment.md)
- **Required inputs:** Stored payment record matching [order number](../concepts/order-number.md); [refund reference](../concepts/refund-reference.md) and positive refund amount from event; [payment provider](../concepts/payment-provider.md) refund and status-inquiry operations; current [Shop time](../concepts/order-cut-off.md#shop-time).
- **Stage behavior:**

Evaluated strictly in top-to-bottom priority order:

| Priority | Current payment state and condition | Action | Output events |
| :---- | :---- | :---- | :---- |
| 1 | `captured`, `refund reference` present in paid or permanently failed refund references | Preserve existing payout or recorded permanent failure (repeated delivery; checked prior to balance check). | — |
| 2 | `captured`, `refund reference` present in pending refund payouts | Preserve pending payout instruction while ongoing provider status inquiry settles payout under [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md) (repeated delivery). | — |
| 3 | `captured`, `refunded amount + pending payout amounts + refund amount <= captured amount` | Record pending payout instruction identified by `refund reference` (strictly disjoint from paid refund references) and instruct provider to pay the granted amount under permanent instruction identifier equal to `refund reference` (reconciling via status inquiry on timeout); upon provider settlement, move `refund reference` from pending to paid and increment [refunded amount](../concepts/payment.md#refunded-amount). Upon permanent provider refusal (`declined`, `400`, `401`, `422` per [ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)), mark that refund `failed` (halting automatic retries) and record a `provider-instruction-failed` escalation. | [Payment Refunded](../events/billing.md#payment-refunded) on settlement; — on permanent refusal |
| 4 | `captured`, `refunded amount + pending payout amounts + refund amount > captured amount` | Refuse payout ([BR-BIL-007](../rules/br-bil-007-refund-limit.md)); preserve payment state and escalate to manual staff operations. | — |
| 5 | `authorized` (capture in progress) | Hold granted refund (one entry per `refund reference`) on the payment for execution once [BIL-R003](#bil-r003-capture-payment) capture settles with the provider. | — |
| 6 | `authorized` (awaiting capture), `capture failed`, or `void failed` | Refuse payout ([BR-BIL-007](../rules/br-bil-007-refund-limit.md)); preserve payment stage without holding or retrying and record a `refund-on-uncaptured-payment` escalation to manual staff operations so the granted refund never stalls silently. | — |
| 7 | `open`, `lapsed`, `closed`, `voided` (contingency) | Refuse payout ([BR-BIL-007](../rules/br-bil-007-refund-limit.md)); preserve payment state and record a `refund-on-uncaptured-payment` escalation to manual staff operations. | — |

- **Rules applied:** [BR-BIL-007](../rules/br-bil-007-refund-limit.md), [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)
- **Requirements:** [FR-BIL-004](../requirements/billing.md), [FR-BIL-008](../requirements/billing.md), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), [FR-GEN-009](../requirements/general.md#contexts-and-announcements), [FR-GEN-011](../requirements/general.md#contexts-and-announcements)
- **Idempotence:** Priority-1 and Priority-2 checks on [refund reference](../concepts/refund-reference.md) and permanent provider instruction identity guarantee at most one payout per granted refund; timed-out payouts reconcile independently via provider status inquiry until settled.

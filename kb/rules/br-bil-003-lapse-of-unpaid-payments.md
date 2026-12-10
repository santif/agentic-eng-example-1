---
type: Business Rule
title: "BR-BIL-003 Lapse of open payments"
description: "An open payment awaiting payment lapses at or after the cut-off once every prior attempt settles as declined."
tags: [billing, payment, time]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-BIL-003
x-spec-rule-kind: behavioral
x-spec-rule-scope: transition
---

# Statement

A [payment](../concepts/payment.md) in stage `open` at or after its [order cut-off](../concepts/order-cut-off.md) (`now >= order cut-off`) that awaits payment (distinct from an open payment holding a pending order cancellation) must transition to `lapsed` immediately when every prior attempt is settled, or upon receiving a `declined` reply for an attempt initiated strictly prior to the cut-off.

# Explanation

An attempt initiated strictly prior to the cut-off remains valid even when the [payment provider](../concepts/payment-provider.md) replies at or after `20:00`: for an open payment awaiting payment, an `authorized` reply confirms authorization ([Payment Authorized](../events/billing.md#payment-authorized)) whereas a `declined` reply announces [Payment Declined](../events/billing.md#payment-declined) and transitions the payment to `lapsed` ([Payment Lapsed](../events/billing.md#payment-lapsed)). Open payments holding a pending cancellation are governed exclusively by [BR-BIL-006](br-bil-006-payment-of-a-cancelled-order.md) in [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation). When `UC-003` accepts cancellation prior to `20:00` and `UC-004` lapses the open payment at `20:00` prior to `Order Cancelled` reaching Billing, `lapsed` and `closed` produce identical `0.00` customer financial settlement while Ordering retains cancellation reason `customer request`.

# Examples

| Payment state at cut-off | Provider reply on active attempt | Resulting stage |
| :---- | :---- | :---- |
| `open`, all attempts settled (awaiting payment) | — | `lapsed` |
| `open`, one attempt in `awaiting reply` (awaiting payment) | `authorized` | `authorized` |
| `open`, one attempt in `awaiting reply` (awaiting payment) | `declined` | `lapsed` |
| `open`, one attempt in `awaiting reply` (pending cancellation) | Handled exclusively by [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation) | `closed` or `voided` ([BR-BIL-006](br-bil-006-payment-of-a-cancelled-order.md)) |
| `authorized` | — | `authorized` |

# Applies in

[UC-004](../use-cases/uc-004-lapse-an-unpaid-payment.md)

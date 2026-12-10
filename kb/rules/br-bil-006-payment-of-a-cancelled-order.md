---
type: Business Rule
title: "BR-BIL-006 Payment of a cancelled order"
description: "Order cancellation closes an open payment and voids an authorized payment."
tags: [billing, payment, lifecycle]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-BIL-006
x-spec-rule-kind: behavioral
x-spec-rule-scope: cross-context
---

# Statement

Upon receiving [Order Cancelled](../events/ordering.md#order-cancelled), [Billing](../contexts/billing.md) must transition an `open` payment to `closed` and must void an `authorized` payment to `voided`. When an attempt stands in `awaiting reply`, Billing records a pending cancellation, takes exclusive ownership of settling that attempt via provider status inquiry until settled, and transitions a `declined` reply to `closed` (announcing `—` and taking precedence over [BR-BIL-003](br-bil-003-lapse-of-unpaid-payments.md)) or executes `open` → `authorized` → `voided` on an `authorized` reply (announcing [Payment Authorized](../events/billing.md#payment-authorized) followed immediately by [Payment Voided](../events/billing.md#payment-voided)).

# Explanation

Both transitions keep customer charge at `0.00`. Emission-order delivery and application per order number ([FR-GEN-011](../requirements/general.md#contexts-and-announcements)) guarantee that [Order Placed](../events/ordering.md#order-placed) precedes [Order Cancelled](../events/ordering.md#order-cancelled) in Billing.

# Examples

| Payment state on `Order Cancelled` | Resulting stage | Output event |
| :---- | :---- | :---- |
| `open` (all attempts settled) | `closed` | — |
| `open` (attempt `awaiting reply` → `declined`, even at or after cut-off) | `closed` | — |
| `open` (attempt `awaiting reply` → `authorized`) | `authorized` → `voided` | `Payment Authorized`, `Payment Voided` |
| `authorized` | `voided` | `Payment Voided` |
| `lapsed`, `closed`, `voided` | Existing stage preserved | — |

# Applies in

[BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation)

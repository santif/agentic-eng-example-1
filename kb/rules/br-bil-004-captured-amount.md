---
type: Business Rule
title: "BR-BIL-004 Captured amount"
description: "An authorized payment captures once for the order's final total, releasing the remaining authorized balance."
tags: [billing, payment]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-BIL-004
x-spec-rule-kind: behavioral
x-spec-rule-scope: cross-context
---

# Statement

A [payment](../concepts/payment.md) in stage `authorized` must transition to stage `captured` exactly once upon receiving [Order Total Finalized](../events/ordering.md#order-total-finalized), capturing a [captured amount](../concepts/payment.md#captured-amount) equal to the order's [final total](../concepts/order-total.md#final-total) and releasing `authorized amount - final total`. When `final total` equals `0.00`, Billing releases the full `authorized amount` and records `captured amount = 0.00`.

# Examples

| Authorized amount | Final total | Captured amount | Released amount |
| :---- | :---- | :---- | :---- |
| `24.91` | `23.79` | `23.79` | `1.12` |
| `24.91` | `24.91` | `24.91` | `0.00` |
| `40.00` | `0.00` | `0.00` | `40.00` |

# Applies in

[BIL-R003](../reactions/billing.md#bil-r003-capture-payment)

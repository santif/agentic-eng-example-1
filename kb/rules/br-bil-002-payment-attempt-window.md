---
type: Business Rule
title: "BR-BIL-002 Payment attempt window"
description: "A payment attempt is permitted while the payment is open, all prior attempts are settled, and Shop time precedes the cut-off."
tags: [billing, payment, time]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-BIL-002
x-spec-rule-kind: behavioral
x-spec-rule-scope: transition
---

# Statement

A [payment attempt](../concepts/payment-attempt.md) may be initiated only when all three conditions hold:

- The [payment](../concepts/payment.md) stands in stage `open`.
- Every prior payment attempt on that payment has settled as `declined`.
- Current [Shop time](../concepts/order-cut-off.md#shop-time) is strictly earlier than the [order cut-off](../concepts/order-cut-off.md) (`now < order cut-off`).

# Explanation

These three guards permit at most one active authorization try at a time so at most one attempt succeeds per payment. A `declined` attempt keeps the payment `open`, allowing retries with the same or another [payment method](../concepts/payment-method.md) strictly prior to the cut-off.

# Examples

| Payment stage | Prior attempts | Current time vs cut-off | Verdict |
| :---- | :---- | :---- | :---- |
| `open` | All `declined` | `19:59` (`< 20:00`) | allowed |
| `open` | One in `awaiting reply` | `19:59` (`< 20:00`) | refused (attempt already in progress) |
| `open` | All `declined` | `20:00` (`>= 20:00`) | refused (cut-off reached) |
| `authorized` | One `authorized` | `19:59` (`< 20:00`) | refused (payment already authorized) |

# Enforcement

[Billing](../contexts/billing.md) refuses any attempt violating these three guards immediately, deciding locally inside Billing while preserving payment state.

# Applies in

[UC-002](../use-cases/uc-002-pay-for-an-order.md)

---
type: Business Rule
title: "BR-BIL-007 Refund limit"
description: "Refunds draw exclusively from captured payments and cumulative refunded amount stays within captured amount."
tags: [billing, payment, refund]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-BIL-007
x-spec-rule-kind: behavioral
x-spec-rule-scope: structure
---

# Statement

Every [refund](../concepts/refund.md) payout must draw exclusively from a [payment](../concepts/payment.md) in stage `captured`, and the cumulative [refunded amount](../concepts/payment.md#refunded-amount) must stay less than or equal to the payment's [captured amount](../concepts/payment.md#captured-amount) (`refunded amount + new refund <= captured amount`).

# Explanation

[Ordering](../contexts/ordering.md) approves refund entitlement; [Billing](../contexts/billing.md) enforces the financial ceiling. A [Refund Granted](../events/ordering.md#refund-granted) event arriving while the payment stands in `authorized` (because capture awaits provider settlement) is held and executed once [BIL-R003](../reactions/billing.md#bil-r003-capture-payment) completes capture.

# Examples

Captured `23.79`:

| Refund request | Prospective cumulative refunded | Verdict |
| :---- | :---- | :---- |
| `1.09` (line 1 refund) | `1.09` | allowed |
| `17.80` (line 3 refund after `1.09`) | `18.89` | allowed |
| `23.79` (single failed-delivery refund from `0.00` refunded) | `23.79` | allowed (exact captured ceiling) |
| `17.80` (duplicate-amount excess after `18.89` refunded) | `36.69` | refused (exceeds `23.79` captured ceiling) |

# Enforcement

[Billing](../contexts/billing.md) refuses any payout exceeding the remaining captured balance, preserves payment state, and escalates to manual staff operations.

# Applies in

[BIL-R004](../reactions/billing.md#bil-r004-pay-refund) · [BIL-R003](../reactions/billing.md#bil-r003-capture-payment)

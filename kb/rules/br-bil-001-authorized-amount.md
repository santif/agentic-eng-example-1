---
type: Business Rule
title: "BR-BIL-001 Authorized amount"
description: "A payment authorizes for exactly the order's maximum total."
tags: [billing, payment]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-BIL-001
x-spec-rule-kind: behavioral
x-spec-rule-scope: structure
---

# Statement

Every [payment](../concepts/payment.md) must authorize for an [authorized amount](../concepts/payment.md#authorized-amount) equal to the [maximum total](../concepts/order-total.md#maximum-total) announced on [Order Placed](../events/ordering.md#order-placed).

# Explanation

[Ordering](../contexts/ordering.md) computes the maximum total under [BR-ORD-015](br-ord-015-maximum-total.md); [Billing](../contexts/billing.md) stores that figure when opening the payment and sends that exact figure on every [payment attempt](../concepts/payment-attempt.md).

# Examples

| Maximum total on `Order Placed` | Attempt authorization instruction | Verdict |
| :---- | :---- | :---- |
| `24.91` | `24.91` | allowed |
| `24.91` | `24.71` | refused |

# Applies in

[BIL-R001](../reactions/billing.md#bil-r001-open-payment) · [UC-002](../use-cases/uc-002-pay-for-an-order.md)

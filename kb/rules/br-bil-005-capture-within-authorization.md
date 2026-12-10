---
type: Business Rule
title: "BR-BIL-005 Capture within authorization"
description: "Captured amount stays less than or equal to authorized amount."
tags: [billing, payment]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-BIL-005
x-spec-rule-kind: behavioral
x-spec-rule-scope: structure
---

# Statement

The [captured amount](../concepts/payment.md#captured-amount) of a [payment](../concepts/payment.md) must be less than or equal to its [authorized amount](../concepts/payment.md#authorized-amount) (`captured amount <= authorized amount`).

# Explanation

Although [BR-ORD-016](br-ord-016-final-total.md) guarantees `final total <= maximum total`, [Billing](../contexts/billing.md) verifies this ceiling independently before instructing the [payment provider](../concepts/payment-provider.md).

# Examples

| Authorized amount | Requested capture (`final total`) | Verdict |
| :---- | :---- | :---- |
| `24.91` | `24.91` | allowed |
| `24.91` | `24.92` | refused (exceeds authorized ceiling) |

# Enforcement

[Billing](../contexts/billing.md) refuses any capture exceeding the authorized amount, preserves stage `authorized`, and escalates to manual staff operations.

# Applies in

[BIL-R003](../reactions/billing.md#bil-r003-capture-payment)

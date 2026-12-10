---
type: Business Rule
title: "BR-GEN-002 Own orders only"
description: "Customers view and act exclusively on orders they placed."
tags: [ordering, billing, general]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-GEN-002
x-spec-rule-kind: behavioral
x-spec-rule-scope: context-wide
---

# Statement

A [customer](../concepts/customer.md) may view, pay for, cancel, or request a line refund for an [order](../concepts/order.md) only when that customer's identifier matches the customer who placed the order.

# Examples

| Order owner | Authenticated requester | Verdict |
| :---- | :---- | :---- |
| Customer `CUST-1` | Customer `CUST-1` | allowed |
| Customer `CUST-1` | Customer `CUST-2` | refused (uniform order-ownership refusal) |

# Enforcement

Each context proceeds exclusively when the submitted [order number](../concepts/order-number.md) identifies a stored record belonging to the authenticated requester; every other order number receives the exact same uniform refusal response, keeping other customers' order existence confidential.

# Applies in

[UC-002](../use-cases/uc-002-pay-for-an-order.md) · [UC-003](../use-cases/uc-003-cancel-an-order.md) · [UC-009](../use-cases/uc-009-request-a-line-refund.md) · [UC-010](../use-cases/uc-010-track-an-order.md)

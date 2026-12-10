---
type: Business Rule
title: "BR-ORD-002 At least one order line"
description: "Every order contains at least one order line."
tags: [ordering, order-content]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-002
x-spec-rule-kind: behavioral
x-spec-rule-scope: structure
---

# Statement

Every [order](../concepts/order.md) must include at least one [order line](../concepts/order-line.md).

# Examples

| Line count in request | Verdict |
| :---- | :---- |
| `1` line | allowed |
| `3` lines | allowed |
| `0` lines (empty list) | refused |

# Enforcement

[Ordering](../contexts/ordering.md) refuses any order request carrying fewer than one order line while preserving existing state.

# Applies in

[UC-001](../use-cases/uc-001-place-an-order.md)

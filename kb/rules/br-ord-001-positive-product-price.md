---
type: Business Rule
title: "BR-ORD-001 Positive product price"
description: "Every product price is strictly positive (at least 1 cent)."
tags: [ordering, catalogue, pricing]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-001
x-spec-rule-kind: behavioral
x-spec-rule-scope: value
---

# Statement

Every [product price](../concepts/product-price.md) must be strictly positive (at least `0.01`, equal to 1 whole cent).

# Explanation

Catalogue entries require a positive unit rate so that every positive picked quantity yields a positive exact line amount.

# Examples

| Product price | Verdict |
| :---- | :---- |
| `0.01` (1 cent) | allowed |
| `2.01` (201 cents) | allowed |
| `0.00` (0 cents) | refused |
| `-1.00` (-100 cents) | refused |

# Enforcement

[Ordering](../contexts/ordering.md) refuses product additions and price updates specifying a price below 1 cent while preserving catalogue state.

# Applies in

[UC-011](../use-cases/uc-011-add-a-product.md) · [UC-012](../use-cases/uc-012-set-a-product-price.md)

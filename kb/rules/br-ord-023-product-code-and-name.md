---
type: Business Rule
title: "BR-ORD-023 Product code and name form"
description: "Every product code and product name contains at least one visible character."
tags: [ordering, catalogue]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-023
x-spec-rule-kind: behavioral
x-spec-rule-scope: value
---

# Statement

Every [product code](../concepts/product-code.md) and product name submitted when adding a [product](../concepts/product.md) must contain at least one visible character.

# Explanation

Catalogue-wide uniqueness of product codes and existence checks on catalogue updates are governed separately by [BR-ORD-025](br-ord-025-product-code-catalogue-registry.md).

# Examples

| Product code | Product name | Verdict |
| :---- | :---- | :---- |
| `"PEAR-CONF"` | `"Conference pears"` | allowed |
| `""` or `"   "` | `"Conference pears"` | refused (product code requires at least one visible character) |
| `"PLUM-RED"` | `"   "` | refused (product name requires at least one visible character) |

# Enforcement

[Ordering](../contexts/ordering.md) accepts product additions exclusively when both product code and product name contain at least one visible character, refusing every other value while preserving catalogue state.

# Applies in

[UC-011](../use-cases/uc-011-add-a-product.md)

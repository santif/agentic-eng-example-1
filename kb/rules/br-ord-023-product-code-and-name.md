---
type: Business Rule
title: "BR-ORD-023 Product code and name form"
description: "Every product code and product name contains at least one visible character."
tags: [ordering, catalogue]
status: draft
generated: { by: "claude-code/claude-opus-5-5", at: "2026-12-10T23:02:01Z" }
x-spec-id: BR-ORD-023
x-spec-rule-kind: behavioral
x-spec-rule-scope: value
---

# Statement

Every [product code](../concepts/product-code.md) and product name submitted when adding a [product](../concepts/product.md) must contain at least one visible character (neither Unicode `White_Space` nor a Unicode control character).

# Explanation

Catalogue-wide uniqueness of product codes and existence checks on catalogue updates are governed separately by [BR-ORD-025](br-ord-025-product-code-catalogue-registry.md).

# Examples

| Product code | Product name | Verdict |
| :---- | :---- | :---- |
| `"PEAR-CONF"` | `"Conference pears"` | allowed |
| `""` or `"   "` | `"Conference pears"` | refused (product code requires at least one visible character) |
| `"PLUM-RED"` | `"   "` | refused (product name requires at least one visible character) |
| `"\u{00A0}"` (only Unicode `White_Space`) or `"\u{0007}"` (only a control character) | `"Conference pears"` | refused (product code requires at least one visible character) |
| `"PLUM-RED"` | `"\u{00A0}"` (only Unicode `White_Space`) or `"\u{0007}"` (only a control character) | refused (product name requires at least one visible character) |

# Enforcement

[Ordering](../contexts/ordering.md) accepts product additions exclusively when both product code and product name contain at least one visible character, refusing every other value while preserving catalogue state.

# Applies in

[UC-011](../use-cases/uc-011-add-a-product.md)

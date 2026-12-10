---
type: Business Rule
title: "BR-ORD-024 Selling method permanence"
description: "A product retains its creation-time selling method permanently across every subsequent catalogue update."
tags: [ordering, catalogue]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-024
x-spec-rule-kind: behavioral
x-spec-rule-scope: transition
---

# Statement

Every [product](../concepts/product.md) must retain the [selling method](../concepts/product.md#selling-method) (`weighed product` or `unit product`, per the closed categorization scheme defined in [product](../concepts/product.md#selling-method)) assigned at creation across every subsequent catalogue update.

# Explanation

Keeping selling method permanent across updates preserves uniform quantity units across historical orders, shipment lines, and pricing formulas. Changing how a good is sold requires withdrawing the existing product ([UC-013](../use-cases/uc-013-change-product-offer-status.md)) and adding a separate product under a distinct [product code](../concepts/product-code.md) ([UC-011](../use-cases/uc-011-add-a-product.md)).

# Examples

| Product state | Requested action | Verdict |
| :---- | :---- | :---- |
| Initial | Add `PEAR-CONF` as `weighed product` | allowed |
| Initial | Add `PEAR-CONF` with selling method `"by box"` | refused (selling method must be `weighed product` or `unit product`) |
| `PEAR-CONF` (`weighed product`) | Withdraw `PEAR-CONF` and add `PEAR-BAG` (`unit product`) | allowed |
| `PEAR-CONF` (`weighed product`) | Alter selling method of `PEAR-CONF` to `unit product` | refused (catalogue updates preserve selling method) |

# Enforcement

[Ordering](../contexts/ordering.md) refuses product additions supplying a value distinct from `weighed product` or `unit product` in [UC-011](../use-cases/uc-011-add-a-product.md), and exposes exclusively price ([UC-012](../use-cases/uc-012-set-a-product-price.md)) and offer-status ([UC-013](../use-cases/uc-013-change-product-offer-status.md)) update operations on registered products.

# Applies in

[UC-011](../use-cases/uc-011-add-a-product.md)

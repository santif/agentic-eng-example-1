---
type: Business Rule
title: "BR-ORD-028 Customer catalogue offer visibility"
description: "Customer catalogue browsing exposes exclusively products currently in status on offer, excluding withdrawn products."
tags: [ordering, catalogue]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T10:00:00Z" }
x-spec-id: BR-ORD-028
x-spec-rule-kind: behavioral
x-spec-rule-scope: context-wide
---

# Statement

When a [customer](../concepts/customer.md) browses the offered catalogue, [Ordering](../contexts/ordering.md) includes exclusively [products](../concepts/product.md) whose current [offer status](../concepts/product.md#offer-status) is `on offer` and excludes every `withdrawn` product regardless of search text or selling-method filter.

# Examples

| Stored products (`product code`, `offer status`) | Customer search text | Returned products |
| :---- | :---- | :---- |
| `PEAR-CONF` (`on offer`), `APPL-GALA` (`withdrawn`) | omitted | `[PEAR-CONF]` |
| `PEAR-CONF` (`on offer`), `PEAR-BOSC` (`withdrawn`) | `"pear"` | `[PEAR-CONF]` (`PEAR-BOSC` excluded because status is `withdrawn`) |
| `APPL-GALA` (`withdrawn`) | `"gala"` | `[]` (empty list) |

# Enforcement

[Ordering](../contexts/ordering.md) restricts customer catalogue browsing in [UC-014](../use-cases/uc-014-browse-the-offered-catalogue.md) permanently to `on offer` products so customers discover exclusively products eligible for new order placement under [BR-ORD-004](br-ord-004-products-on-offer.md).

# Applies in

[UC-014](../use-cases/uc-014-browse-the-offered-catalogue.md)

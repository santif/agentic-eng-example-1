---
type: Business Rule
title: "BR-ORD-030 Customer order list filtering and sort order"
description: "Customer order list queries filter by case-insensitive order number search and closed order stages, sort deterministically with descending order number tie-breaking, and derive stage-coherent summary fields."
tags: [ordering, lifecycle]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T10:00:00Z" }
x-spec-id: BR-ORD-030
x-spec-rule-kind: behavioral
x-spec-rule-scope: context-wide
---

# Statement

When listing a [customer](../concepts/customer.md)'s [orders](../concepts/order.md), optional search text (when non-blank) matches case-insensitively as a substring of [order number](../concepts/order-number.md); optional stage filter accepts exclusively one of the closed seven [order stages](../concepts/order.md#stage) (`awaiting payment`, `confirmed`, `finalized`, `dispatched`, `delivered`, `undelivered`, `cancelled`); and optional sort order accepts exclusively descending placement timestamp (default when omitted, tie-broken by descending lexicographical order number) or ascending [delivery date](../concepts/delivery-date.md) (tie-broken by descending lexicographical order number). Each returned summary includes [final total](../concepts/order-total.md#final-total) exclusively once the order has been finalized (`finalized`, `dispatched`, `delivered`, or `undelivered`), projects displayed payment status from the closed five-case set (`open`, `authorized`, `captured`, `voided`, `closed at 0.00`), and marks cancellation eligible exclusively when current [Shop time](../concepts/order-cut-off.md#shop-time) strictly precedes [order cut-off](../concepts/order-cut-off.md) and stage is `awaiting payment` or `confirmed`. Any unrecognized stage or sort value is refused.

# Examples

| Customer orders (`order number`, `stage`, placement timestamp, `delivery date`) | Filter, sort order, and Shop time | Outcome | Verdict |
| :---- | :---- | :---- | :---- |
| `O-1001` (placed `10:00`), `O-1002` (placed `10:00`) | sort omitted (default descending placement timestamp) | `[O-1002, O-1001]` (timestamp tie broken by descending lexicographical order number) | allowed |
| `O-1001` (delivery `2026-04-12`), `O-1003` (delivery `2026-04-12`), `O-1002` (delivery `2026-04-13`) | sort ascending delivery date | `[O-1003, O-1001, O-1002]` (delivery-date tie broken by descending lexicographical order number) | allowed |
| `O-1001` (`confirmed`), `O-1002` (`delivered`) | search `"o-1002"` | `[O-1002]` (case-insensitive order number match) | allowed |
| `O-1001` (`confirmed`), `O-1002` (`delivered`) | stage `confirmed` | `[O-1001]` | allowed |
| `O-1001` (`confirmed`, cut-off `2026-04-11T19:00:00Z`) | Shop time `2026-04-11T18:59:59Z` (strictly before cut-off) | cancellation eligible (`true`), final total omitted | allowed |
| `O-1001` (`confirmed`, cut-off `2026-04-11T19:00:00Z`), `O-1002` (`finalized`, final total `2379`) | Shop time `2026-04-11T19:00:00Z` (at exact cut-off) | `O-1001`: cancellation ineligible (`false`), final total omitted; `O-1002`: cancellation ineligible (`false`), final total `2379` | allowed |
| `O-1001` (`confirmed`) | stage `"shipped"` | `none` | refused (unknown order stage filter) |
| `O-1001` (`confirmed`) | sort `"amount descending"` | `none` | refused (unknown customer order sort order) |

# Enforcement

[Ordering](../contexts/ordering.md) validates stage and sort criteria against their closed sets before querying the authenticated customer's orders, refusing unrecognized values while preserving domain state.

# Applies in

[UC-016](../use-cases/uc-016-list-customer-orders.md)

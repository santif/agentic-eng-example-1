---
type: Business Rule
title: "BR-GEN-004 List cursor continuation"
description: "A paginated list continuation cursor must be well-formed and bound to the active list query, filter criteria, and sort order, resuming strictly after the cursor boundary entry."
tags: [ordering, shipping, general]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T10:00:00Z" }
x-spec-id: BR-GEN-004
x-spec-rule-kind: behavioral
x-spec-rule-scope: value
---

# Statement

Whenever a continuation cursor is supplied to a paginated list query, it must decode as an authentic opaque token issued for that same list query under identical filter criteria and sort order; the returned page begins strictly after the cursor's boundary key (sort key and primary identifier) and includes a next-page continuation cursor exclusively when at least one additional matching entry remains beyond the returned page. Any malformed continuation cursor or cursor bound to different filter criteria, sort order, or list query is refused.

# Examples

| Active query, filter, and sort order | Matching entries in sort order | Page size | Supplied continuation cursor | Returned page and next-page continuation cursor | Verdict |
| :---- | :---- | :---- | :---- | :---- | :---- |
| Catalogue (search `"pear"`, ascending product name) | `[PEAR-A, PEAR-B, PEAR-C]` (`3` entries) | `2` | omitted | `[PEAR-A, PEAR-B]`, next-page cursor bound to `PEAR-B`, search `"pear"`, ascending product name | allowed |
| Catalogue (search `"pear"`, ascending product name) | `[PEAR-A, PEAR-B, PEAR-C]` (`3` entries) | `2` | cursor bound to `PEAR-B`, search `"pear"`, ascending product name | `[PEAR-C]`, no next-page cursor | allowed |
| Catalogue (search `"pear"`, ascending product name) | `[PEAR-A, PEAR-B]` (`2` entries, exact page boundary) | `2` | omitted | `[PEAR-A, PEAR-B]`, no next-page cursor | allowed |
| Catalogue (search `"pear"`, ascending product name) | `[PEAR-A, PEAR-B, PEAR-C]` (`3` entries) | `2` | `"%%%not-a-valid-cursor%%%"` | `none` | refused (malformed continuation cursor) |
| Catalogue (search `"pear"`, ascending product price) | `[PEAR-A, PEAR-B, PEAR-C]` (`3` entries) | `2` | cursor bound to `PEAR-B`, search `"pear"`, ascending product name | `none` | refused (continuation cursor mismatched with active sort order) |
| Catalogue (search `"apple"`, ascending product name) | `[PEAR-A, PEAR-B, PEAR-C]` (`3` entries) | `2` | cursor bound to `PEAR-B`, search `"pear"`, ascending product name | `none` | refused (continuation cursor mismatched with active filter criteria) |

# Enforcement

[Ordering](../contexts/ordering.md) and [Shipping](../contexts/shipping.md) bind every emitted continuation cursor to the query kind, normalized active filter criteria, active sort order, and boundary sort/primary key, refusing malformed or mismatched cursors while preserving domain state.

# Applies in

[UC-014](../use-cases/uc-014-browse-the-offered-catalogue.md) · [UC-015](../use-cases/uc-015-list-catalogue-products.md) · [UC-016](../use-cases/uc-016-list-customer-orders.md) · [UC-017](../use-cases/uc-017-list-carrier-shipments.md)

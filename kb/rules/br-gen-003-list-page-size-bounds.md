---
type: Business Rule
title: "BR-GEN-003 List page size bounds"
description: "Every paginated list query accepts an optional page size from 1 to 100 inclusive and defaults to 20 when omitted."
tags: [ordering, shipping, general]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T10:00:00Z" }
x-spec-id: BR-GEN-003
x-spec-rule-kind: behavioral
x-spec-rule-scope: value
---

# Statement

Every paginated list query accepts an optional whole-number page size ranging from `1` to `100` entries inclusive and defaults to `20` entries when omitted; any page size below `1` or above `100` is refused while preserving domain state.

# Examples

| Supplied page size | Effective page size | Verdict |
| :---- | :---- | :---- |
| omitted | `20` | allowed |
| `1` | `1` | allowed |
| `20` | `20` | allowed |
| `100` | `100` | allowed |
| `0` | `none` | refused (page size below minimum `1`) |
| `-5` | `none` | refused (page size below minimum `1`) |
| `101` | `none` | refused (page size above maximum `100`) |

# Enforcement

[Ordering](../contexts/ordering.md) and [Shipping](../contexts/shipping.md) validate the requested page size prior to executing any paginated query and refuse out-of-range or malformed page sizes without modifying domain state.

# Applies in

[UC-014](../use-cases/uc-014-browse-the-offered-catalogue.md) · [UC-015](../use-cases/uc-015-list-catalogue-products.md) · [UC-016](../use-cases/uc-016-list-customer-orders.md) · [UC-017](../use-cases/uc-017-list-carrier-shipments.md)

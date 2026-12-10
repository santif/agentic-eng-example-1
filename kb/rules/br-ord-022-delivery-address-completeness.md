---
type: Business Rule
title: "BR-ORD-022 Delivery address completeness"
description: "Every delivery address populates recipient name, street and number, city, and postcode with visible characters."
tags: [ordering, order-content]
status: draft
generated: { by: "claude-code/claude-opus-5-5", at: "2026-12-10T23:02:01Z" }
x-spec-id: BR-ORD-022
x-spec-rule-kind: behavioral
x-spec-rule-scope: structure
---

# Statement

Every [delivery address](../concepts/delivery-address.md) must populate all four fields (`recipient name`, `street and number`, `city`, and `postcode`), each containing at least one visible character (neither Unicode `White_Space` nor a Unicode control character).

# Examples

| Field values | Verdict |
| :---- | :---- |
| `"Ada Lovelace"`, `"12 High St"`, `"London"`, `"SW1A 1AA"` | allowed |
| `""` or `"   "` in any field | refused (field requires at least one visible character) |
| `"\u{00A0}\u{3000}"` (only Unicode `White_Space`) in any field | refused (field requires at least one visible character) |
| `"\u{0007}"` (only a control character) in any field | refused (field requires at least one visible character) |
| `"\u{00A0}London"` (Unicode `White_Space` beside visible characters) in any field | allowed |

# Enforcement

[Ordering](../contexts/ordering.md) accepts a delivery address exclusively when all four fields contain at least one visible character, refusing every other address while naming each offending field.

# Applies in

[UC-001](../use-cases/uc-001-place-an-order.md)

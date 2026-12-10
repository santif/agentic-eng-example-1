---
type: Business Rule
title: "BR-ORD-022 Delivery address completeness"
description: "Every delivery address populates recipient name, street and number, city, and postcode with visible characters."
tags: [ordering, order-content]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-022
x-spec-rule-kind: behavioral
x-spec-rule-scope: structure
---

# Statement

Every [delivery address](../concepts/delivery-address.md) must populate all four fields (`recipient name`, `street and number`, `city`, and `postcode`), each containing at least one visible character.

# Examples

| Field values | Verdict |
| :---- | :---- |
| `"Ada Lovelace"`, `"12 High St"`, `"London"`, `"SW1A 1AA"` | allowed |
| `""` or `"   "` in any field | refused (field requires at least one visible character) |

# Enforcement

[Ordering](../contexts/ordering.md) accepts a delivery address exclusively when all four fields contain at least one visible character, refusing every other address while naming each offending field.

# Applies in

[UC-001](../use-cases/uc-001-place-an-order.md)

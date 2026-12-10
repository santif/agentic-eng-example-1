---
type: Business Rule
title: "BR-ORD-027 Delivery note form"
description: "An optional delivery note, when supplied, contains 1 to 200 Unicode code points, neither begins nor ends with an ASCII space (U+0020), and contains no Unicode control characters."
tags: [ordering, order-content]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T21:47:47Z" }
x-spec-id: BR-ORD-027
x-spec-rule-kind: behavioral
x-spec-rule-scope: value
---

# Statement

An [order](../concepts/order.md) may optionally carry a `delivery note`. Whenever a `delivery note` is supplied, it must contain between `1` and `200` Unicode code points (scalar values), must neither begin nor end with an ASCII space (`U+0020`), and must not contain any Unicode control character (`U+0000`–`U+001F`, `U+007F`, or `U+0080`–`U+009F`).

# Examples

| Input value | Verdict |
| :---- | :---- |
| omitted (no delivery note) | allowed |
| `"Leave by the back gate"` (`22` code points) | allowed |
| `"A"` (`1` code point) | allowed |
| `198` ASCII `'a'` + `"e\u{0301}"` (`200` Unicode code points, `199` graphemes) | allowed |
| `199` ASCII `'a'` + `"e\u{0301}"` (`201` Unicode code points, `200` graphemes) | refused (length exceeds `200` code points) |
| `""` (`0` code points) | refused (length below `1` code point) |
| `" Leave by the back gate"` (leading `U+0020`) | refused (leading `U+0020` space) |
| `"Leave by the back gate "` (trailing `U+0020`) | refused (trailing `U+0020` space) |
| `"\u{00A0}Ring bell\u{00A0}"` (leading and trailing `U+00A0`, neither `U+0020` nor control) | allowed |
| `"Line 1\nLine 2"` (contains C0 control `U+000A`) | refused (control character) |
| `"Ring\u{007F}bell"` (contains DEL control `U+007F`) | refused (control character) |
| `"Ring\u{0085}bell"` (contains C1 control `U+0085`) | refused (control character) |

# Enforcement

[Ordering](../contexts/ordering.md) evaluates this rule during order placement alongside the other accumulated content rules, refusing any invalid `delivery note` while naming the `delivery_note` field.

# Applies in

[UC-001](../use-cases/uc-001-place-an-order.md)

---
type: Business Rule
title: "BR-SHP-009 Tracking number form"
description: "A tracking number contains 1 to 64 Unicode code points, neither begins nor ends with an ASCII space (U+0020), and contains no Unicode control characters."
tags: [shipping, dispatch]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T22:22:30Z" }
x-spec-id: BR-SHP-009
x-spec-rule-kind: behavioral
x-spec-rule-scope: value
---

# Statement

Every [tracking number](../concepts/tracking-number.md) must contain between `1` and `64` Unicode code points (scalar values), must neither begin nor end with an ASCII space (`U+0020`), and must not contain any Unicode control character (`U+0000`–`U+001F`, `U+007F`, or `U+0080`–`U+009F`).

# Examples

| Input value | Verdict |
| :---- | :---- |
| `"TRACK-22"` (`8` code points) | allowed |
| `"A"` (`1` code point) | allowed |
| `62` ASCII `'A'` + `"e\u{0301}"` (`64` Unicode code points, `63` graphemes) | allowed |
| `63` ASCII `'A'` + `"e\u{0301}"` (`65` Unicode code points, `64` graphemes) | refused (length exceeds `64` code points) |
| `""` (`0` code points) | refused (length below `1` code point) |
| `" TRACK-22"` (leading `U+0020`) | refused (leading `U+0020` space) |
| `"TRACK-22 "` (trailing `U+0020`) | refused (trailing `U+0020` space) |
| `"\u{00A0}TRACK-22\u{00A0}"` (leading and trailing `U+00A0`, neither `U+0020` nor control) | allowed |
| `"TRACK\n22"` (contains C0 control `U+000A`) | refused (control character) |
| `"TRACK\u{007F}22"` (contains DEL control `U+007F`) | refused (control character) |
| `"TRACK\u{0085}22"` (contains C1 control `U+0085`) | refused (control character) |

# Enforcement

[Shipping](../contexts/shipping.md) refuses dispatch confirmations carrying a tracking number violating the code-point length, `U+0020` boundary, or control-character bounds.

# Applies in

[UC-007](../use-cases/uc-007-dispatch-a-shipment.md)

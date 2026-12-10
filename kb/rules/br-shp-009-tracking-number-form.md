---
type: Business Rule
title: "BR-SHP-009 Tracking number form"
description: "A tracking number contains 1 to 64 printable characters with visible characters at first and last positions."
tags: [shipping, dispatch]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-SHP-009
x-spec-rule-kind: behavioral
x-spec-rule-scope: value
---

# Statement

Every [tracking number](../concepts/tracking-number.md) must have length from `1` to `64` characters, consist exclusively of printable characters, and hold visible characters at both its first and last positions.

# Examples

| Input value | Verdict |
| :---- | :---- |
| `"TRACK-22"` | allowed |
| `""` (length 0) | refused (length below `1`) |
| `" TRACK-22"` (leading space) | refused (leading whitespace) |
| `"TRACK-22 "` (trailing space) | refused (trailing whitespace) |
| `65` printable characters | refused (length exceeds `64`) |

# Enforcement

[Shipping](../contexts/shipping.md) refuses dispatch confirmations carrying a tracking number violating the length, printable-character, or boundary-visibility bounds.

# Applies in

[UC-007](../use-cases/uc-007-dispatch-a-shipment.md)

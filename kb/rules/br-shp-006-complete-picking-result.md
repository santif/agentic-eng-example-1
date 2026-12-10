---
type: Business Rule
title: "BR-SHP-006 Complete picking result"
description: "A picking result supplies exactly one picked quantity for every shipment line of its shipment."
tags: [shipping, picking]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-SHP-006
x-spec-rule-kind: behavioral
x-spec-rule-scope: structure
---

# Statement

A [picking result](../concepts/picking-result.md) must supply a one-to-one set of entries containing exactly one [picked quantity](../concepts/shipment-line.md#picked-quantity) for every [product code](../concepts/product-code.md) present on its [shipment](../concepts/shipment.md)'s [shipment lines](../concepts/shipment-line.md).

# Explanation

Depleted products require an explicit picked quantity of `0`; every product code on the shipment appears once in a valid submission.

# Examples

Shipment lines `PEAR-CONF`, `APPL-GALA`:

| Submitted product codes | Verdict |
| :---- | :---- |
| `PEAR-CONF: 540 g`, `APPL-GALA: 0 g` | allowed |
| `PEAR-CONF: 540 g` (strict subset of shipment lines) | refused (covers fewer product codes than the shipment contains) |
| `PEAR-CONF: 540 g`, `PEAR-CONF: 500 g`, `APPL-GALA: 0 g` | refused (duplicate product code) |
| `PEAR-CONF: 540 g`, `APPL-GALA: 0 g`, `OIL-OLIV-1L: 1 piece` | refused (extra product code distinct from shipment lines) |

# Enforcement

[Shipping](../contexts/shipping.md) accepts a picking result exclusively when its submitted product codes match the shipment's product codes one-to-one, refusing every partial, duplicated, or extra-code submission while naming each offending product code.

# Applies in

[UC-006](../use-cases/uc-006-pick-a-shipment.md)

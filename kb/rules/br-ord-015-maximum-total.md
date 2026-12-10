---
type: Business Rule
title: "BR-ORD-015 Maximum total"
description: "Maximum total is the maximum merchandise total (weighed lines at requested weight plus tolerance) plus delivery fee."
tags: [ordering, pricing]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-015
x-spec-rule-kind: definitional
x-spec-rule-scope: derivation
---

# Statement

The [maximum total](../concepts/order-total.md#maximum-total) of an [order](../concepts/order.md) is its [maximum merchandise total](../concepts/merchandise-total.md#maximum-merchandise-total) plus its [delivery fee](../concepts/delivery-fee.md). The maximum merchandise total applies [BR-ORD-011](br-ord-011-merchandise-total.md) to each line's upper weight limit (`requested weight + weight tolerance`, [BR-SHP-003](br-shp-003-weight-tolerance.md)) for every [weighed product](../concepts/weighed-product.md), and `requested piece count` for every [unit product](../concepts/unit-product.md).

# Explanation

Ordering communicates the maximum total to the customer before payment, and Billing authorizes that exact amount ([BR-BIL-001](br-bil-001-authorized-amount.md)).

# Examples

| Lines and delivery fee | Maximum merchandise total | Maximum total |
| :---- | :---- | :---- |
| Two `500 g` lines at `2.01`/kg (upper weight limit `550 g` each = `110.55` cents each) + `2` pieces at `8.90` (`1,780` cents); delivery fee `4.90` | `20.01` (`2,001.1` cents rounded) | `24.91` |
| One `10,000 g` line at `2.00`/kg (upper weight limit `11,000 g` = `2,200` cents); delivery fee `4.90` (estimated `20.00 < 40.00`) | `22.00` | `26.90` |
| One `50 g` line at `0.01`/kg (upper weight limit `55 g` = `0.055` cents) + `1` piece at `40.00` (`4,000` cents); delivery fee `0.00` (estimated `40.00 >= 40.00`) | `40.00` (`4,000.055` cents rounded) | `40.00` |

# Applies in

[UC-001](../use-cases/uc-001-place-an-order.md)

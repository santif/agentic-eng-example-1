---
type: Business Rule
title: "BR-ORD-025 Product code catalogue registry"
description: "Every added product carries a unique product code across the catalogue, and every price or offer-status update targets a registered product code."
tags: [ordering, catalogue]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-025
x-spec-rule-kind: behavioral
x-spec-rule-scope: context-wide
---

# Statement

Every [product](../concepts/product.md) added to the catalogue must carry a [product code](../concepts/product-code.md) distinct from all previously registered catalogue products, and every product price update or offer-status change must reference a registered product code.

# Examples

| Catalogue state | Requested operation | Verdict |
| :---- | :---- | :---- |
| `PEAR-CONF` available (distinct from all registered codes) | Add `PEAR-CONF` ([UC-011](../use-cases/uc-011-add-a-product.md)) | allowed |
| `PEAR-CONF` registered | Add `PEAR-CONF` ([UC-011](../use-cases/uc-011-add-a-product.md)) | refused (duplicate product code) |
| `PEAR-CONF` registered | Set price or offer status of `PEAR-CONF` ([UC-012](../use-cases/uc-012-set-a-product-price.md), [UC-013](../use-cases/uc-013-change-product-offer-status.md)) | allowed |
| `FIG-FRESH` (distinct from every registered product code) | Set price or offer status of `FIG-FRESH` ([UC-012](../use-cases/uc-012-set-a-product-price.md), [UC-013](../use-cases/uc-013-change-product-offer-status.md)) | refused (product code differs from all registered catalogue codes) |

# Enforcement

[Ordering](../contexts/ordering.md) accepts product additions exclusively for product codes distinct from all previously registered codes, and accepts price or offer-status updates exclusively for registered product codes; every other request is refused while preserving catalogue state.

# Applies in

[UC-011](../use-cases/uc-011-add-a-product.md) · [UC-012](../use-cases/uc-012-set-a-product-price.md) · [UC-013](../use-cases/uc-013-change-product-offer-status.md)

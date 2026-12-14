---
type: Business Rule
title: "BR-ORD-029 Catalogue query filtering and sort order"
description: "Catalogue queries filter by case-insensitive code or name search and closed selling-method and offer-status sets, and sort deterministically with ascending product code tie-breaking."
tags: [ordering, catalogue]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T10:00:00Z" }
x-spec-id: BR-ORD-029
x-spec-rule-kind: behavioral
x-spec-rule-scope: context-wide
---

# Statement

When querying [products](../concepts/product.md) in the catalogue, optional search text (when non-blank) matches case-insensitively as a substring of [product code](../concepts/product-code.md) or product name; optional [selling method](../concepts/product.md#selling-method) filter accepts exclusively `weighed` or `unit`; optional merchandiser [offer status](../concepts/product.md#offer-status) filter accepts exclusively `on offer` or `withdrawn`; and optional sort order accepts exclusively one of four closed cases — ascending product name (default when omitted, tie-broken by ascending lexicographical product code), ascending lexicographical product code, ascending [product price](../concepts/product-price.md) (tie-broken by ascending lexicographical product code), or descending product price (tie-broken by ascending lexicographical product code). Any unrecognized filter or sort value is refused.

# Examples

| Stored products (`product code`, `product name`, `selling method`, `product price`, `offer status`) | Filter and sort criteria | Outcome | Verdict |
| :---- | :---- | :---- | :---- |
| `PEAR-B` (`"Pear"`, `weighed`, `250`, `on offer`), `PEAR-A` (`"Pear"`, `weighed`, `250`, `on offer`) | sort omitted (default ascending product name) | `[PEAR-A, PEAR-B]` (name tie broken by ascending lexicographical product code) | allowed |
| `PEAR-CONF` (`"Conference pears"`, `weighed`, `320`, `on offer`), `OIL-OLIV` (`"Extra virgin olive oil"`, `unit`, `950`, `on offer`) | search `"conf"` | `[PEAR-CONF]` (case-insensitive product name match) | allowed |
| `PEAR-CONF` (`"Conference pears"`, `weighed`, `320`, `on offer`), `OIL-OLIV` (`"Extra virgin olive oil"`, `unit`, `950`, `on offer`) | search `"oil-"` | `[OIL-OLIV]` (case-insensitive product code match) | allowed |
| `PEAR-CONF` (`weighed`, `on offer`), `PEAR-BOSC` (`weighed`, `withdrawn`), `OIL-OLIV` (`unit`, `withdrawn`) | selling method `weighed`, offer status `withdrawn` (merchandiser query) | `[PEAR-BOSC]` | allowed |
| `PEAR-CONF` (`280`), `APPL-GALA` (`280`), `OIL-OLIV` (`950`) | sort ascending product price | `[APPL-GALA, PEAR-CONF, OIL-OLIV]` (price tie broken by ascending lexicographical product code) | allowed |
| `PEAR-CONF` (`280`), `APPL-GALA` (`280`), `OIL-OLIV` (`950`) | sort descending product price | `[OIL-OLIV, APPL-GALA, PEAR-CONF]` (price tie broken by ascending lexicographical product code) | allowed |
| `PEAR-CONF` (`weighed`, `on offer`) | selling method `"bulk"` | `none` | refused (unknown selling-method filter) |
| `PEAR-CONF` (`weighed`, `on offer`) | offer status `"archived"` (merchandiser query) | `none` | refused (unknown offer-status filter) |
| `PEAR-CONF` (`weighed`, `on offer`) | sort `"newest"` | `none` | refused (unknown catalogue sort order) |

# Enforcement

[Ordering](../contexts/ordering.md) validates all filter and sort criteria against their closed sets before reading or slicing the catalogue, refusing unrecognized values while preserving domain state.

# Applies in

[UC-014](../use-cases/uc-014-browse-the-offered-catalogue.md) · [UC-015](../use-cases/uc-015-list-catalogue-products.md)

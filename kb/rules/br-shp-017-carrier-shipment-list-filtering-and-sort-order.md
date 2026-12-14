---
type: Business Rule
title: "BR-SHP-017 Carrier shipment list filtering and sort order"
description: "Carrier shipment list queries filter by case-insensitive order, tracking, or postcode search, the four carrier-visible stages, and valid ISO delivery dates, and sort deterministically."
tags: [shipping, dispatch, delivery]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T10:00:00Z" }
x-spec-id: BR-SHP-017
x-spec-rule-kind: behavioral
x-spec-rule-scope: context-wide
---

# Statement

When a [carrier](../concepts/carrier.md) lists eligible [shipments](../concepts/shipment.md), optional search text (when non-blank) matches case-insensitively as a substring of [order number](../concepts/order-number.md), [tracking number](../concepts/tracking-number.md) (when present), or [delivery address](../concepts/delivery-address.md) postcode; optional stage filter accepts exclusively the closed four-stage carrier-visible set (`picked`, `dispatched`, `delivered`, `delivery failed`); optional [delivery date](../concepts/delivery-date.md) filter accepts exclusively a valid calendar date (`YYYY-MM-DD`); and optional sort order accepts exclusively ascending delivery date (default when omitted, tie-broken by ascending [order cut-off](../concepts/order-cut-off.md) and ascending lexicographical order number) or ascending lexicographical order number. Any non-carrier-visible or unknown stage, invalid calendar date, or unrecognized sort order is refused.

# Examples

| Eligible shipments (`order number`, `stage`, `delivery date`, postcode, `tracking number`) | Filter and sort criteria | Outcome | Verdict |
| :---- | :---- | :---- | :---- |
| `O-1009` (`2026-04-12`), `O-1003` (`2026-04-12`), `O-1001` (`2026-04-13`) | sort omitted (default ascending delivery date) | `[O-1003, O-1009, O-1001]` (same-day tie broken by ascending cut-off and ascending lexicographical order number) | allowed |
| `O-1009` (`2026-04-12`), `O-1003` (`2026-04-12`), `O-1001` (`2026-04-13`) | sort ascending lexicographical order number | `[O-1001, O-1003, O-1009]` | allowed |
| `O-1003` (`dispatched`, postcode `"SW1A 1AA"`, tracking `"TRK-100"`), `O-1009` (`picked`, postcode `"EC1A 1BB"`, tracking `none`) | search `"trk-100"` | `[O-1003]` (case-insensitive tracking number match) | allowed |
| `O-1003` (`dispatched`, postcode `"SW1A 1AA"`, tracking `"TRK-100"`), `O-1009` (`picked`, postcode `"EC1A 1BB"`, tracking `none`) | search `"ec1a"` | `[O-1009]` (case-insensitive postcode match) | allowed |
| `O-1003` (`dispatched`, `2026-04-12`), `O-1009` (`picked`, `2026-04-12`), `O-1010` (`picked`, `2026-04-13`) | stage `picked`, delivery date `2026-04-12` | `[O-1009]` | allowed |
| `O-1009` (`picked`, `2026-04-12`) | stage `"awaiting picking"` | `none` | refused (stage outside carrier-visible filter set) |
| `O-1009` (`picked`, `2026-04-12`) | delivery date `"2026-02-30"` | `none` | refused (invalid calendar date filter) |
| `O-1009` (`picked`, `2026-04-12`) | sort `"latest"` | `none` | refused (unknown carrier shipment sort order) |

# Enforcement

[Shipping](../contexts/shipping.md) validates stage, delivery date, and sort criteria prior to executing the query and refuses invalid criteria while preserving domain state.

# Applies in

[UC-017](../use-cases/uc-017-list-carrier-shipments.md)

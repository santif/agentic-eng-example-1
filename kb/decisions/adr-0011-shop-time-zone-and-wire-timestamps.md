---
type: Architecture Decision
title: "ADR-0011 Shop time zone, daylight saving rules, and UTC wire format"
description: "Fix the Shop's civil time zone to IANA Europe/London (configurable via SHOP_TIME_ZONE) for cut-off evaluation and e-mail formatting while serializing all wire timestamps in RFC 3339 UTC."
tags: [ordering, billing, shipping, notifications, decision, time]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:30:00-03:00" }
x-spec-id: ADR-0011
---

# Context

[Shop time](../concepts/order-cut-off.md#shop-time) governs [order cut-off](../concepts/order-cut-off.md) calculation (`20:00` on the day before delivery, [BR-ORD-007](../rules/br-ord-007-order-cut-off.md)), cut-off comparisons across contexts, and customer e-mail wording. Leaving the IANA zone unnamed makes DST transitions ambiguous and leaves HTTP/event timestamp encoding unspecified.

# Decision

1. **Civil time zone:** Set the Shop's default civil time zone to IANA `Europe/London`, configurable at runtime via `SHOP_TIME_ZONE` (validated against the IANA tz database at startup in `kit/rust/civil-time` and `kit/gleam/civil_time`).
2. **Cut-off and DST rule:** Compute `order cut-off` as wall-clock `20:00:00` on `delivery date - 1 day` in `SHOP_TIME_ZONE`, then convert that civil instant to UTC (`20:00:00Z` during GMT/winter; `19:00:00Z` during BST/summer). Because `20:00` never falls inside Europe/London's 01:00/02:00 DST transition hours, every cut-off resolves unambiguously to a single UTC instant.
3. **Wire format:** Serialize every timestamp in HTTP bodies, query responses, and event envelopes as whole-second RFC 3339 UTC (`YYYY-MM-DDTHH:MM:SSZ`). Format human-readable timestamps inside Notifications e-mails in `SHOP_TIME_ZONE`.

# Consequences

- All four contexts compare cut-off instants uniformly in UTC while honoring local London civil time across GMT and BST transitions.
- Wire contracts (`contracts/http/` and `contracts/events/`) enforce one canonical UTC timestamp format without mixed offsets.

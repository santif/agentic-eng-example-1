---
type: Business Rule
title: "BR-NTF-003 Time window wording against order cut-off"
description: "A payment-declined or order-confirmed letter classifies its action window as open until order cut-off strictly before cut-off and closed at or after cut-off."
tags: [notifications, definitional, classification, notification, time]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-id: BR-NTF-003
x-spec-rule-kind: definitional
x-spec-rule-scope: classification
---

# Statement

The [time window](../concepts/notification-letter.md#time-window) carried by an `attempt declined` or `confirmed` [notification letter](../concepts/notification-letter.md) is `open until` the retained [order cut-off](../concepts/order-cut-off.md) when the triggering event's occurrence timestamp strictly precedes `order cut-off`, and `closed` when the occurrence timestamp equals or exceeds `order cut-off`.

# Explanation

An in-flight payment attempt started before cut-off may settle (`Payment Declined` or `Payment Authorized` followed by `Order Confirmed`) at or after `order cut-off`. Classifying the window against the event's occurrence timestamp prevents instructing a customer to retry payment or cancel an order after the deadline has already passed.

# Examples

| Retained `order cut-off` | Event occurrence timestamp | Classified window |
| :---- | :---- | :---- |
| `2026-03-03T20:00:00Z` | `2026-03-03T19:59:59Z` | `open until 2026-03-03T20:00:00Z` |
| `2026-03-03T20:00:00Z` | `2026-03-03T20:00:00Z` | `closed` |
| `2026-03-03T20:00:00Z` | `2026-03-03T20:01:00Z` | `closed` |

# Consequences

Every payment-declined and order-confirmed notice accurately communicates whether customer action remains permitted.

# Enforcement

Evaluated deterministically inside Notifications' pure decision function using the recipient's retained `order cut-off` and the event's occurrence timestamp.

# Applies in

- [NTF-R002](../reactions/notifications.md#ntf-r002-compose-payment-declined-letter)
- [NTF-R003](../reactions/notifications.md#ntf-r003-compose-order-confirmed-letter)

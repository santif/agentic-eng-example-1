---
type: Business Rule
title: "BR-NTF-001 Known recipient required before composing letters"
description: "Notifications must hold outside events arriving before Order Placed and compose their letters in arrival order immediately after the awaiting-payment letter once Order Placed supplies recipient contact details."
tags: [notifications, behavioral, transition, notification]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-NTF-001
x-spec-rule-kind: behavioral
x-spec-rule-scope: transition
---

# Statement

[Notifications](../contexts/notifications.md) must compose no [notification letter](../concepts/notification-letter.md) while an order's [recipient](../concepts/recipient.md) stays in stage `unknown`. Every outside event from [Billing](../contexts/billing.md) or [Shipping](../contexts/shipping.md) received prior to [Order Placed](../events/ordering.md#order-placed) must be appended to the recipient's waiting list; upon receiving `Order Placed`, Notifications must transition the recipient to `active` and compose the `awaiting payment` letter followed by one letter for each waiting event in arrival order.

# Explanation

Because Billing, Shipping, and Ordering announce events asynchronously on independent schedules, an outside event such as `Payment Declined` may reach Notifications before `Order Placed` delivers the customer's e-mail address and [order cut-off](../concepts/order-cut-off.md). Holding waiting news preserves causal readability (the customer receives the order-placed confirmation first) without losing any earlier event.

# Examples

| Initial recipient stage | Received event | Resulting stage | Letters composed (in order) |
| :---- | :---- | :---- | :---- |
| Absent | `Payment Declined` | `unknown` (waiting: `[Payment Declined]`) | None |
| `unknown` (waiting: `[Payment Declined]`) | `Order Placed` | `active` | `awaiting payment`, `attempt declined` |
| Absent | `Order Placed` | `active` | `awaiting payment` |

# Consequences

Every customer receives zero e-mails before an address is known and always receives the awaiting-payment notice prior to any queued Billing or Shipping notice.

# Enforcement

Enforced inside Notifications' reaction pipeline when loading and updating the `recipient` record.

# Applies in

- [NTF-R001](../reactions/notifications.md#ntf-r001-record-recipient-and-awaiting-payment-letter)
- [NTF-R002](../reactions/notifications.md#ntf-r002-compose-payment-declined-letter)
- [NTF-R006](../reactions/notifications.md#ntf-r006-compose-shipment-dispatched-letter)
- [NTF-R007](../reactions/notifications.md#ntf-r007-compose-shipment-delivered-letter)
- [NTF-R009](../reactions/notifications.md#ntf-r009-compose-payment-refunded-letter)

---
type: Business Rule
title: "BR-NTF-002 Cancelled order notice suppression"
description: "Once Notifications records Order Cancelled, it must suppress subsequent Payment Declined, Shipment Dispatched, and Shipment Delivered letters while continuing to compose Payment Refunded letters."
tags: [notifications, behavioral, transition, notification]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-NTF-002
x-spec-rule-kind: behavioral
x-spec-rule-scope: transition
---

# Statement

Once an order's [recipient](../concepts/recipient.md) enters stage `of cancelled order` upon handling [Order Cancelled](../events/ordering.md#order-cancelled), [Notifications](../contexts/notifications.md) must compose zero [notification letters](../concepts/notification-letter.md) for subsequent [Payment Declined](../events/billing.md#payment-declined), [Shipment Dispatched](../events/shipping.md#shipment-dispatched), or [Shipment Delivered](../events/shipping.md#shipment-delivered) events, while still composing a `refunded` letter if a [Payment Refunded](../events/billing.md#payment-refunded) event arrives.

# Explanation

In a post-handover or late-attempt race, `Order Cancelled` may reach Notifications before `Shipment Dispatched`, `Shipment Delivered`, or `Payment Declined`. Sending a dispatch or decline notice after telling the customer the order is cancelled at `0.00` charge creates contradictory customer communication. Conversely, if `Shipment Dispatched` reached Notifications first, the subsequent `Order Cancelled` letter supersedes it explicitly.

# Examples

| Current recipient stage | Received event | Resulting stage | Letters composed |
| :---- | :---- | :---- | :---- |
| `active` | `Order Cancelled` | `of cancelled order` | `cancelled` |
| `of cancelled order` | `Shipment Dispatched` | `of cancelled order` | None |
| `of cancelled order` | `Shipment Delivered` | `of cancelled order` | None |
| `of cancelled order` | `Payment Declined` | `of cancelled order` | None |
| `of cancelled order` | `Payment Refunded` | `of cancelled order` | `refunded` |
| `active` | `Shipment Dispatched`, then `Order Cancelled` | `of cancelled order` | `dispatched`, then `cancelled` |

# Consequences

A customer never receives misleading shipping or payment-decline updates after receiving a cancellation notice.

# Enforcement

Enforced by stage matching on `recipient` inside Notifications' pure decision function.

# Applies in

- [NTF-R002](../reactions/notifications.md#ntf-r002-compose-payment-declined-letter)
- [NTF-R004](../reactions/notifications.md#ntf-r004-record-cancellation-and-compose-cancelled-letter)
- [NTF-R006](../reactions/notifications.md#ntf-r006-compose-shipment-dispatched-letter)
- [NTF-R007](../reactions/notifications.md#ntf-r007-compose-shipment-delivered-letter)
- [NTF-R009](../reactions/notifications.md#ntf-r009-compose-payment-refunded-letter)

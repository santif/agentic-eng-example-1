---
type: Business Rule
title: "BR-GEN-002 Own orders only"
description: "Customers view and act exclusively on orders they placed."
tags: [ordering, billing, general]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T09:45:00Z" }
x-spec-id: BR-GEN-002
x-spec-rule-kind: behavioral
x-spec-rule-scope: context-wide
---

# Statement

A [customer](../concepts/customer.md) may list, view, pay for, cancel, or request a line refund for an [order](../concepts/order.md) only when that customer's identifier matches the customer who placed the order.

# Examples

| Order owner | Authenticated requester | Verdict |
| :---- | :---- | :---- |
| Customer `CUST-1` | Customer `CUST-1` | allowed |
| Customer `CUST-1` | Customer `CUST-2` | refused (uniform order-ownership refusal) |

# Enforcement

For single-order operations targeting an [order number](../concepts/order-number.md), each context proceeds exclusively when the submitted order number identifies a stored record belonging to the authenticated requester, returning the exact same uniform refusal response for every other order number so other customers' order existence stays confidential. When listing a customer's orders in [UC-016](../use-cases/uc-016-list-customer-orders.md), [Ordering](../contexts/ordering.md) selects exclusively stored orders whose customer identifier equals the authenticated customer.

# Applies in

[UC-002](../use-cases/uc-002-pay-for-an-order.md) · [UC-003](../use-cases/uc-003-cancel-an-order.md) · [UC-009](../use-cases/uc-009-request-a-line-refund.md) · [UC-010](../use-cases/uc-010-track-an-order.md) · [UC-016](../use-cases/uc-016-list-customer-orders.md)

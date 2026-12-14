---
type: Noun Concept
title: "customer"
description: "A customer is a person who places, pays for, cancels, and tracks orders and requests line refunds."
tags: [ordering, billing, role]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T09:45:00Z" }
x-spec-concept-kind: role
x-spec-owner-context: ordering
---

# Definition

A person who places [orders](order.md) with the Shop.

# Classification

- Concept kind: `role`
- Owner context: [Ordering](../contexts/ordering.md)

# Structure

- Identified prior to request processing ([FR-GEN-001](../requirements/general.md#requesters)).
- Properties: customer identifier; e-mail address receiving order notifications ([FR-NTF-001](../requirements/notifications.md) through [FR-NTF-009](../requirements/notifications.md)).
- [Billing](../contexts/billing.md) records the customer identifier from [Order Placed](../events/ordering.md#order-placed) to enforce ownership during payment attempts ([BR-GEN-002](../rules/br-gen-002-own-orders-only.md)).

# Verb concepts

- a customer *browses* `on offer` [products](product.md) in the catalogue
- a customer *places* an [order](order.md)
- a customer *makes* a [payment attempt](payment-attempt.md) for an order they placed
- a customer *cancels* an order they placed
- a customer *requests* a [refund](refund.md) for an [order line](order-line.md) of an order they placed
- a customer *lists* and *tracks* orders they placed

# Governing rules

[BR-GEN-002](../rules/br-gen-002-own-orders-only.md) · [BR-ORD-018](../rules/br-ord-018-customer-cancellation.md) · [BR-ORD-021](../rules/br-ord-021-line-refund.md) · [BR-ORD-028](../rules/br-ord-028-customer-catalogue-offer-visibility.md) · [BR-ORD-030](../rules/br-ord-030-customer-order-list-filtering-and-sort-order.md)

---
type: Use Case
title: "UC-012 Set a product price"
description: "Merchandiser updates the current positive product price of an existing product for future orders."
tags: [ordering, command, catalogue, pricing]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-id: UC-012
x-spec-operation-kind: command
x-spec-trigger: actor
x-spec-validation-mode: short-circuit
---

# Goal

A [merchandiser](../concepts/merchandiser.md) updates the current [product price](../concepts/product-price.md) of an existing [product](../concepts/product.md) for subsequent orders while keeping [agreed prices](../concepts/order-line.md#agreed-price) on placed orders intact.

# Actors and context

- Primary actor: [merchandiser](../concepts/merchandiser.md)
- Owning context: [Ordering](../contexts/ordering.md)

# Trigger

The [merchandiser](../concepts/merchandiser.md) submits a price update request carrying [request identifier](../concepts/request-identifier.md), [product code](../concepts/product-code.md), and replacement [product price](../concepts/product-price.md).

# Required inputs

- Trigger inputs: authenticated [merchandiser](../concepts/merchandiser.md) identifier, [request identifier](../concepts/request-identifier.md), [product code](../concepts/product-code.md), replacement [product price](../concepts/product-price.md).
- Reference inputs: current product catalogue; recorded prior requests for this requester.

# Preconditions

The [merchandiser](../concepts/merchandiser.md) is authenticated ([FR-GEN-001](../requirements/general.md#requesters)).

# Main success scenario

1. Ordering verifies [request identifier](../concepts/request-identifier.md) idempotence ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md)).
2. Ordering verifies that the [product code](../concepts/product-code.md) matches a registered catalogue [product](../concepts/product.md) ([BR-ORD-025](../rules/br-ord-025-product-code-catalogue-registry.md)) and that the replacement [product price](../concepts/product-price.md) is at least `0.01` ([BR-ORD-001](../rules/br-ord-001-positive-product-price.md)).
3. Ordering replaces the product's current price for future orders (preserving [agreed prices](../concepts/order-line.md#agreed-price) on all previously placed orders under [BR-ORD-009](../rules/br-ord-009-agreed-price.md)) and returns confirmation synchronously to the [merchandiser](../concepts/merchandiser.md).

# Extensions

- **1a. Repeated request with identical request details.** Ordering returns original confirmation while preserving catalogue state ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md)).
- **1b. Request identifier reused with conflicting request details.** Ordering refuses with a request-identifier conflict while preserving catalogue state.
- **2a. Product code differs from every registered catalogue code, or replacement price falls below `0.01`.** Ordering refuses locally, stating the violated rule, while preserving catalogue state.

# Refusal outcomes

| Refusal outcome | Triggering rule | State impact | Output events |
| :---- | :---- | :---- | :---- |
| Request identifier conflict | [BR-GEN-001](../rules/br-gen-001-repeated-requests.md) | Preserved | — |
| Product code differs from all registered catalogue codes | [BR-ORD-025](../rules/br-ord-025-product-code-catalogue-registry.md) | Preserved | — |
| Product price below `0.01` | [BR-ORD-001](../rules/br-ord-001-positive-product-price.md) | Preserved | — |

# What happens next

Setting a product price completes locally inside [Ordering](../contexts/ordering.md).

# Rules applied

[BR-ORD-001](../rules/br-ord-001-positive-product-price.md) · [BR-ORD-025](../rules/br-ord-025-product-code-catalogue-registry.md) · [BR-GEN-001](../rules/br-gen-001-repeated-requests.md)

# Downstream rules

[BR-ORD-009](../rules/br-ord-009-agreed-price.md)

# Requirements

[FR-ORD-001](../requirements/ordering.md) · [FR-GEN-001](../requirements/general.md#requesters) · [FR-GEN-003](../requirements/general.md#requesters)

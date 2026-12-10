---
type: Use Case
title: "UC-011 Add a product"
description: "Merchandiser adds a product with unique product code, product name, permanent selling method, and positive initial price."
tags: [ordering, command, catalogue]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-id: UC-011
x-spec-operation-kind: command
x-spec-trigger: actor
x-spec-validation-mode: short-circuit
---

# Goal

A [merchandiser](../concepts/merchandiser.md) adds a [product](../concepts/product.md) to the Shop catalogue in status `on offer`.

# Actors and context

- Primary actor: [merchandiser](../concepts/merchandiser.md)
- Owning context: [Ordering](../contexts/ordering.md)

# Trigger

The [merchandiser](../concepts/merchandiser.md) submits a product addition request carrying [request identifier](../concepts/request-identifier.md), [product code](../concepts/product-code.md), product name, [selling method](../concepts/product.md#selling-method) (`weighed product` or `unit product`), and initial [product price](../concepts/product-price.md).

# Required inputs

- Trigger inputs: authenticated [merchandiser](../concepts/merchandiser.md) identifier, [request identifier](../concepts/request-identifier.md), [product code](../concepts/product-code.md), product name, [selling method](../concepts/product.md#selling-method), initial [product price](../concepts/product-price.md).
- Reference inputs: current product catalogue; recorded prior requests for this requester.

# Preconditions

The [merchandiser](../concepts/merchandiser.md) is authenticated ([FR-GEN-001](../requirements/general.md#requesters)).

# Main success scenario

1. Ordering verifies [request identifier](../concepts/request-identifier.md) idempotence ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md)).
2. Ordering verifies that [product code](../concepts/product-code.md) and product name contain at least one visible character ([BR-ORD-023](../rules/br-ord-023-product-code-and-name.md)), that the product code is distinct from all previously registered catalogue codes ([BR-ORD-025](../rules/br-ord-025-product-code-catalogue-registry.md)), that [selling method](../concepts/product.md#selling-method) belongs to the closed two-case set (`weighed product` or `unit product`) and binds permanently ([BR-ORD-024](../rules/br-ord-024-selling-method-permanence.md)), and that the initial [product price](../concepts/product-price.md) is at least `0.01` ([BR-ORD-001](../rules/br-ord-001-positive-product-price.md)).
3. Ordering stores the [product](../concepts/product.md) in status `on offer` and returns confirmation synchronously to the [merchandiser](../concepts/merchandiser.md).

# Extensions

- **1a. Repeated request with identical request details.** Ordering returns original confirmation while preserving catalogue state ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md)).
- **1b. Request identifier reused with conflicting request details.** Ordering refuses with a request-identifier conflict while preserving catalogue state.
- **2a. Product code or product name violates the visible-character rule, product code already registered, selling method differs from `weighed product` or `unit product`, or initial price falls below `0.01`.** Ordering refuses locally, stating the violated rule, while preserving catalogue state.

# Refusal outcomes

| Refusal outcome | Triggering rule | State impact | Output events |
| :---- | :---- | :---- | :---- |
| Request identifier conflict | [BR-GEN-001](../rules/br-gen-001-repeated-requests.md) | Preserved | — |
| Product code or product name requires at least one visible character | [BR-ORD-023](../rules/br-ord-023-product-code-and-name.md) | Preserved | — |
| Duplicate product code | [BR-ORD-025](../rules/br-ord-025-product-code-catalogue-registry.md) | Preserved | — |
| Selling method requires `weighed product` or `unit product` | [BR-ORD-024](../rules/br-ord-024-selling-method-permanence.md) | Preserved | — |
| Product price below `0.01` | [BR-ORD-001](../rules/br-ord-001-positive-product-price.md) | Preserved | — |

# What happens next

Adding a product completes locally inside [Ordering](../contexts/ordering.md).

# Rules applied

[BR-ORD-001](../rules/br-ord-001-positive-product-price.md) · [BR-ORD-023](../rules/br-ord-023-product-code-and-name.md) · [BR-ORD-024](../rules/br-ord-024-selling-method-permanence.md) · [BR-ORD-025](../rules/br-ord-025-product-code-catalogue-registry.md) · [BR-GEN-001](../rules/br-gen-001-repeated-requests.md)

# Requirements

[FR-ORD-001](../requirements/ordering.md) · [FR-GEN-001](../requirements/general.md#requesters) · [FR-GEN-003](../requirements/general.md#requesters)

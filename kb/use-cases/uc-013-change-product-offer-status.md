---
type: Use Case
title: "UC-013 Change product offer status"
description: "Merchandiser sets an existing product to on offer or withdrawn for future orders."
tags: [ordering, command, catalogue]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-id: UC-013
x-spec-operation-kind: command
x-spec-trigger: actor
x-spec-validation-mode: short-circuit
---

# Goal

A [merchandiser](../concepts/merchandiser.md) withdraws an existing [product](../concepts/product.md) from new order placement or returns a withdrawn product to `on offer`.

# Actors and context

- Primary actor: [merchandiser](../concepts/merchandiser.md)
- Owning context: [Ordering](../contexts/ordering.md)

# Trigger

The [merchandiser](../concepts/merchandiser.md) submits an offer status request carrying [request identifier](../concepts/request-identifier.md), [product code](../concepts/product-code.md), and target [offer status](../concepts/product.md#offer-status) (`on offer` or `withdrawn`).

# Required inputs

- Trigger inputs: authenticated [merchandiser](../concepts/merchandiser.md) identifier, [request identifier](../concepts/request-identifier.md), [product code](../concepts/product-code.md), target [offer status](../concepts/product.md#offer-status).
- Reference inputs: current product catalogue; recorded prior requests for this requester.

# Preconditions

The [merchandiser](../concepts/merchandiser.md) is authenticated ([FR-GEN-001](../requirements/general.md#requesters)).

# Main success scenario

1. Ordering verifies [request identifier](../concepts/request-identifier.md) idempotence ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md)).
2. Ordering verifies that the [product code](../concepts/product-code.md) matches a registered catalogue [product](../concepts/product.md) ([BR-ORD-025](../rules/br-ord-025-product-code-catalogue-registry.md)) and that target [offer status](../concepts/product.md#offer-status) belongs to the closed two-case set (`on offer` or `withdrawn`).
3. Ordering sets the product's offer status to `on offer` or `withdrawn` (accepting a fresh request specifying the product's current offer status as a state-preserving update, governing future placement checks under [BR-ORD-004](../rules/br-ord-004-products-on-offer.md) while preserving all previously placed orders) and returns confirmation synchronously to the [merchandiser](../concepts/merchandiser.md).

# Extensions

- **1a. Repeated request with identical request details.** Ordering returns original confirmation while preserving catalogue state ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md)).
- **1b. Request identifier reused with conflicting request details.** Ordering refuses with a request-identifier conflict while preserving catalogue state.
- **2a. Product code differs from every registered catalogue code.** Ordering refuses locally while preserving catalogue state.
- **2b. Target offer status differs from `on offer` and `withdrawn`.** Ordering refuses locally while preserving catalogue state ([offer status](../concepts/product.md#offer-status)).

# Refusal outcomes

| Refusal outcome | Triggering rule | State impact | Output events |
| :---- | :---- | :---- | :---- |
| Request identifier conflict | [BR-GEN-001](../rules/br-gen-001-repeated-requests.md) | Preserved | — |
| Product code differs from all registered catalogue codes | [BR-ORD-025](../rules/br-ord-025-product-code-catalogue-registry.md) | Preserved | — |
| Target offer status requires `on offer` or `withdrawn` | [offer status](../concepts/product.md#offer-status) | Preserved | — |

# What happens next

Changing product offer status completes locally inside [Ordering](../contexts/ordering.md).

# Rules applied

[BR-ORD-025](../rules/br-ord-025-product-code-catalogue-registry.md) · [BR-GEN-001](../rules/br-gen-001-repeated-requests.md)

# Downstream rules

[BR-ORD-004](../rules/br-ord-004-products-on-offer.md)

# Requirements

[FR-ORD-001](../requirements/ordering.md) · [FR-GEN-001](../requirements/general.md#requesters) · [FR-GEN-003](../requirements/general.md#requesters)

---
type: Taxonomy
title: "Domain taxonomy"
description: "This taxonomy defines the classification of noun concepts, business rules, operations, and event reactions aligned with Domain Modeling Made Functional."
tags: [ordering, billing, shipping, notifications, general]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
---

# Purpose

This taxonomy classifies every knowledge document in the Shop bundle under defined business categories so each specification artifact corresponds directly to Domain Modeling Made Functional (DMMF) constructs while preserving business vocabulary in domain files.

# Noun concept taxonomy (`x-spec-concept-kind`)

Every document in [concepts/](../concepts/index.md) belongs to exactly one of nine concept kinds, determined by its ontological role in the domain:

- **Participants** classify as `role`.
- **Entities with identity** separate by identity scope and cross-context reference: an entity carrying a globally unique domain identifier referenced independently across operations or contexts classifies as `subject` (including [refund](../concepts/refund.md), identified globally by [refund reference](../concepts/refund-reference.md) across Ordering and Billing), whereas a subordinate component addressed exclusively inside one parent `subject` classifies as `part` (including [payment attempt](../concepts/payment-attempt.md), whose provider instruction identifier serves internal Billing reconciliation). Both `subject` and `part` may carry internal lifecycle stages.
- **Static specializations** of a `subject` within a permanent categorization scheme classify as `category` (for example, [weighed product](../concepts/weighed-product.md) and [unit product](../concepts/unit-product.md) specialize [product](../concepts/product.md)).
- **Values identified by equality** partition into five kinds: `composite` (named fields or structured collection), `choice` (closed set of mutually exclusive cases, with optional per-case data), `measure` (numerical or monetary quantity family with defined unit and precision rules), `temporal` (calendar date or timestamp in [Shop time](../concepts/order-cut-off.md#shop-time)), and `identifier` (opaque or format-constrained naming token).

Where a value term displays traits of multiple value kinds, classification follows precedence `composite` > `choice` > `measure` > `temporal` > `identifier`.

| Kind | Definition | DMMF correspondence | Examples in the Shop |
| :---- | :---- | :---- | :---- |
| `role` | Participant (person, staff member, or external company) that initiates requests, executes physical tasks, or acts as an external counterparty. | Actor, command initiator, external counterparty / anti-corruption boundary | [customer](../concepts/customer.md), [picker](../concepts/picker.md), [carrier](../concepts/carrier.md), [payment provider](../concepts/payment-provider.md) |
| `subject` | Independent domain entity with an enduring business identifier whose state progresses through lifecycle stages or controlled updates. | Entity with identity, per-stage state machine, aggregate root candidate | [order](../concepts/order.md), [payment](../concepts/payment.md), [shipment](../concepts/shipment.md), [product](../concepts/product.md), [refund](../concepts/refund.md) |
| `part` | Component belonging to one parent `subject`, identified relative to that parent, optionally carrying its own internal stages. | Subordinate entity inside a parent boundary | [order line](../concepts/order-line.md), [shipment line](../concepts/shipment-line.md), [payment attempt](../concepts/payment-attempt.md) |
| `category` | Static specialization of a `subject` within a closed categorization scheme whose membership stays permanent for the subject's lifetime. | Static sum-type case / specialized subtype of a subject | [weighed product](../concepts/weighed-product.md), [unit product](../concepts/unit-product.md) |
| `composite` | Value composed of named properties or a structured collection of entries, identified strictly by value equality. | Record type (product type) or constrained collection type | [delivery address](../concepts/delivery-address.md), [picking result](../concepts/picking-result.md) |
| `choice` | Value defined by a closed set of mutually exclusive cases; individual cases carry optional case-specific properties (spanning label-only schemes such as [offer status](../concepts/product.md#offer-status) or [refund reason](../concepts/refund.md#refund-reason) and property-carrying alternatives such as [delivery outcome](../concepts/delivery-outcome.md)). | Discriminated union (sum type) | [quantity](../concepts/quantity.md), [delivery outcome](../concepts/delivery-outcome.md) |
| `measure` | Numerical or monetary quantity (or stage-bound measure family) with a defined unit, bounds, precision rule, and domain role. | Constrained simple type with unit and precision semantics; rational intermediates such as [exact line amount](../concepts/line-amount.md#exact-line-amount) map to distinct types separate from whole-cent [money amounts](../concepts/money-amount.md) | [money amount](../concepts/money-amount.md), [product price](../concepts/product-price.md), [line amount](../concepts/line-amount.md), [order total](../concepts/order-total.md), [weight tolerance](../concepts/weight-tolerance.md) |
| `temporal` | Calendar date or timestamp interpreted in [Shop time](../concepts/order-cut-off.md#shop-time). | Constrained temporal simple type | [delivery date](../concepts/delivery-date.md), [order cut-off](../concepts/order-cut-off.md) |
| `identifier` | Opaque or format-constrained token naming a subject, a request, or an external payment instrument. | Single-case wrapper type for identity | [order number](../concepts/order-number.md), [product code](../concepts/product-code.md), [tracking number](../concepts/tracking-number.md), [request identifier](../concepts/request-identifier.md), [refund reference](../concepts/refund-reference.md), [payment method](../concepts/payment-method.md) |

## Vocabulary ownership (`x-spec-owner-context`)

Every noun concept declares one ownership value:

| Value | Meaning | DMMF correspondence |
| :---- | :---- | :---- |
| `ordering` | Canonical definition owned by [Ordering](../contexts/ordering.md). | Native type in Ordering; downstream contexts receive published contract fields. |
| `billing` | Canonical definition owned by [Billing](../contexts/billing.md). | Native type in Billing; separate from Ordering, Shipping, and Notifications. |
| `shipping` | Canonical definition owned by [Shipping](../contexts/shipping.md). | Native type in Shipping; separate from Ordering, Billing, and Notifications. |
| `notifications` | Canonical definition owned by [Notifications](../contexts/notifications.md). | Native type in Notifications (`recipient`, `notification letter`). |
| `shared` | Domain primitive (`money amount`, `quantity`, `weight tolerance`, `request identifier`) sharing uniform units across contexts while each context enforces local rules. | Local context type per bounded context (translated across event contracts). |

# Business rule hierarchy (`x-spec-rule-kind` and `x-spec-rule-scope`)

Every document in [rules/](../rules/index.md) belongs to a two-level hierarchy: `x-spec-rule-kind` states whether the rule defines a fact or governs behavior, and `x-spec-rule-scope` partitions each kind by consistency boundary.

## Rule kind (`x-spec-rule-kind`)

| Kind | Meaning | Permitted scopes |
| :---- | :---- | :---- |
| `definitional` | States how a domain value is derived or how a category is determined. | `derivation`, `classification` |
| `behavioral` | States a constraint, permission, or obligation enforced on domain state or actions. | `value`, `structure`, `transition`, `context-wide`, `cross-context` |

## Rule scope (`x-spec-rule-scope`)

Every behavioral rule isolates one consistency boundary (`x-spec-rule-scope`). Where a single business requirement pairs two tightly coupled clauses at the same scope (such as code and name character form in `BR-ORD-023`, catalogue uniqueness and existence in `BR-ORD-025`, permanence and context-wide uniqueness of tracking numbers in `BR-SHP-010`, or the two automatic cancellation triggers in `BR-ORD-019`), the rule carries the broadest scope required to enforce all of its clauses while preserving one permanent identifier:

| Scope | Parent kind | Consistency boundary | DMMF correspondence |
| :---- | :---- | :---- | :---- |
| `derivation` | `definitional` | Deterministic calculation from domain inputs. | Pure domain function. |
| `classification` | `definitional` | Deterministic category assignment from domain inputs. | Pure classifier returning a choice or stage type. |
| `value` | `behavioral` | Constraint on a single atomic value (bounds, increment, character form). | Smart constructor returning validated value or error. |
| `structure` | `behavioral` | Invariant across fields of a composite or across a `subject` and its `part` components that holds whenever the structure exists. | Invariant checked at construction or update of the subject boundary. |
| `transition` | `behavioral` | Stage precondition, permitted state change, permanence across updates, carrier or stage guard, or time-window check evaluated at one specific operation on one `subject`. | State-machine transition function accepting valid source stage type plus clock or actor input. |
| `context-wide` | `behavioral` | Set-wide uniqueness, catalogue lookup, requester ownership, idempotence, or external counterparty reconciliation within one context. | Workflow dependency (lookup, registry, or provider port) checked prior to state commit. |
| `cross-context` | `behavioral` | Eventual consistency across two autonomous bounded contexts via published events. | Asynchronous event reaction (saga in DMMF) triggered by a business event. |

# Operation profile (`x-spec-operation-kind`, `x-spec-trigger`, `x-spec-validation-mode`)

Every document in [use-cases/](../use-cases/index.md) declares an operational profile. `x-spec-trigger` is derived deterministically from `x-spec-operation-kind` (`command` and `query` derive `actor`; `scheduled-action` derives `time`) and is recorded explicitly for mechanical filtering.

## Operation kind (`x-spec-operation-kind`)

| Kind | Derived trigger (`x-spec-trigger`) | Behavior | DMMF correspondence |
| :---- | :---- | :---- | :---- |
| `command` | `actor` | Validates actor request, updates one context's state, returns synchronous response to actor, and announces any resulting domain events. | Command-triggered workflow pipeline. |
| `scheduled-action` | `time` | Triggered when Shop time reaches a boundary, updates eligible subjects, announces events. | Time-triggered workflow taking clock and eligible records as inputs. |
| `query` | `actor` | Returns a read-only view built from one context's stored records while preserving domain state. | CQRS query / read-side projection. |

## Validation mode (`x-spec-validation-mode`)

Write operations (`command` and `scheduled-action`) select either `accumulate` or `short-circuit`; read operations (`query`) carry `read-only`:

| Mode | Applies to | Behavior | DMMF correspondence |
| :---- | :---- | :---- | :---- |
| `accumulate` | Write operations | Evaluates every independent content rule and reports all detected violations together (after initial idempotence and stage guards). | Applicative validation combining errors before downstream pipeline steps. |
| `short-circuit` | Write operations | Evaluates sequential guards and halts at the first violated precondition or rule. | Monadic `Result` chaining (`bind` / computation expressions). |
| `read-only` | Queries | Authenticates the requester (and verifies customer order ownership for customer views) and returns stored view data. | CQRS query handler returning a read-side view. |

# Event reaction taxonomy

Documents in [reactions/](../reactions/index.md) specify the 24 asynchronous event reactions triggered by published [business events](../events/index.md). Each reaction belongs to one bounded context and one of three roles:

- **Decision reaction**: Updates a lifecycle `subject` (`order`, `payment`, `shipment`, or `refund`), enforces context rules, and announces any resulting downstream events (`ORD-R001` to `ORD-R007`, `ORD-R009`, `BIL-R001` to `BIL-R004`, `SHP-R001`, `SHP-R002`).
- **View-update reaction**: Updates the customer tracking view from external billing facts while preserving all lifecycle subject stages (`ORD-R008`).
- **Notification reaction**: Updates local `recipient` state and composes customer `notification letters` without announcing business events (`NTF-R001` to `NTF-R009`).

Each reaction specifies a stage behavior matrix covering every stage of its target subject, distinguishing reachable transitions, repeated deliveries, and contingency rows.

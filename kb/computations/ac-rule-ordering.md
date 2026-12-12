---
type: Attested Computation
title: "AC-RULE-ORDERING Ordering and general business rules"
description: "Deterministic verification of general and Ordering business rules (BR-GEN-001..004, BR-ORD-001..030) against the production Rust domain crate."
tags: [ordering, computation, attestation]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T10:30:00Z" }
x-spec-id: AC-RULE-ORDERING
x-spec-computation-kind: rule
---

# Specification

Attests general and Ordering business rules against `ordering-domain` and `workflow`:

- [BR-GEN-001](../rules/br-gen-001-repeated-requests.md)
- [BR-GEN-002](../rules/br-gen-002-own-orders-only.md)
- [BR-GEN-003](../rules/br-gen-003-list-page-size-bounds.md)
- [BR-GEN-004](../rules/br-gen-004-list-cursor-continuation.md)
- [BR-ORD-001](../rules/br-ord-001-positive-product-price.md)
- [BR-ORD-002](../rules/br-ord-002-at-least-one-order-line.md)
- [BR-ORD-003](../rules/br-ord-003-one-line-per-product.md)
- [BR-ORD-004](../rules/br-ord-004-products-on-offer.md)
- [BR-ORD-005](../rules/br-ord-005-requested-weight.md)
- [BR-ORD-006](../rules/br-ord-006-requested-piece-count.md)
- [BR-ORD-007](../rules/br-ord-007-order-cut-off.md)
- [BR-ORD-008](../rules/br-ord-008-placement-before-cut-off.md)
- [BR-ORD-009](../rules/br-ord-009-agreed-price.md)
- [BR-ORD-010](../rules/br-ord-010-exact-line-amount.md)
- [BR-ORD-011](../rules/br-ord-011-merchandise-total.md)
- [BR-ORD-012](../rules/br-ord-012-line-amounts.md)
- [BR-ORD-013](../rules/br-ord-013-minimum-order-value.md)
- [BR-ORD-014](../rules/br-ord-014-delivery-fee.md)
- [BR-ORD-015](../rules/br-ord-015-maximum-total.md)
- [BR-ORD-016](../rules/br-ord-016-final-total.md)
- [BR-ORD-017](../rules/br-ord-017-confirmation.md)
- [BR-ORD-018](../rules/br-ord-018-customer-cancellation.md)
- [BR-ORD-019](../rules/br-ord-019-automatic-cancellation.md)
- [BR-ORD-020](../rules/br-ord-020-refund-on-failed-delivery.md)
- [BR-ORD-021](../rules/br-ord-021-line-refund.md)
- [BR-ORD-022](../rules/br-ord-022-delivery-address-completeness.md)
- [BR-ORD-023](../rules/br-ord-023-product-code-and-name.md)
- [BR-ORD-024](../rules/br-ord-024-selling-method-permanence.md)
- [BR-ORD-025](../rules/br-ord-025-product-code-catalogue-registry.md)
- [BR-ORD-026](../rules/br-ord-026-quantity-measure-match.md)
- [BR-ORD-027](../rules/br-ord-027-delivery-note-form.md)
- [BR-ORD-028](../rules/br-ord-028-customer-catalogue-offer-visibility.md)
- [BR-ORD-029](../rules/br-ord-029-catalogue-query-filtering-and-sort-order.md)
- [BR-ORD-030](../rules/br-ord-030-customer-order-list-filtering-and-sort-order.md)

# Parameters

- Context scope: `ordering` (`34` rules, `143` `# Examples` rows)

# Runtime

- Runtime artifact: `Cargo.toml`
- Runtime artifact: `Cargo.lock`
- Runtime artifact: `services/bins/rule-executor/Cargo.toml`
- Runtime artifact: `services/bins/rule-executor/src`
- Runtime artifact: `services/crates/ordering-domain/Cargo.toml`
- Runtime artifact: `services/crates/ordering-domain/src`
- Runtime artifact: `services/crates/billing-domain/Cargo.toml`
- Runtime artifact: `services/crates/billing-domain/src`
- Runtime artifact: `services/crates/shipping-domain/Cargo.toml`
- Runtime artifact: `services/crates/shipping-domain/src`
- Runtime artifact: `services/crates/notifications-domain/Cargo.toml`
- Runtime artifact: `services/crates/notifications-domain/src`
- Runtime artifact: `kit/rust/clock/Cargo.toml`
- Runtime artifact: `kit/rust/clock/src`
- Runtime artifact: `kit/rust/workflow/Cargo.toml`
- Runtime artifact: `kit/rust/workflow/src`

```sh
cargo run --quiet --package rule-executor -- --context ordering
```

# Verification

- Exit code: `0`
- Expect json field: `context=ordering`
- Expect json field: `status=passed`
- Expect json field: `failed=0`
- Expect json field: `cases_failed=0`

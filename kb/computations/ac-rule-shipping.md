---
type: Attested Computation
title: "AC-RULE-SHIPPING Shipping business rules"
description: "Deterministic verification of Shipping business rules (BR-SHP-001..015) against the production Rust domain crate."
tags: [shipping, computation, attestation]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T17:30:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: AC-RULE-SHIPPING
x-spec-computation-kind: rule
---

# Specification

Attests Shipping business rules against `shipping-domain`:

- [BR-SHP-001](../rules/br-shp-001-one-shipment-per-confirmed-order.md)
- [BR-SHP-002](../rules/br-shp-002-picking-after-cut-off.md)
- [BR-SHP-003](../rules/br-shp-003-weight-tolerance.md)
- [BR-SHP-004](../rules/br-shp-004-picked-weight.md)
- [BR-SHP-005](../rules/br-shp-005-picked-piece-count.md)
- [BR-SHP-006](../rules/br-shp-006-complete-picking-result.md)
- [BR-SHP-007](../rules/br-shp-007-unfulfillable-shipment.md)
- [BR-SHP-008](../rules/br-shp-008-dispatch-of-picked-shipments.md)
- [BR-SHP-009](../rules/br-shp-009-tracking-number-form.md)
- [BR-SHP-010](../rules/br-shp-010-tracking-number-permanence.md)
- [BR-SHP-011](../rules/br-shp-011-one-delivery-outcome.md)
- [BR-SHP-012](../rules/br-shp-012-shipment-of-a-cancelled-order.md)
- [BR-SHP-013](../rules/br-shp-013-delivery-outcome-timestamp.md)
- [BR-SHP-014](../rules/br-shp-014-dispatching-carrier-authority.md)
- [BR-SHP-015](../rules/br-shp-015-dispatch-handover-timestamp.md)

# Parameters

- Context scope: `shipping` (`15` rules, `54` `# Examples` rows)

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
cargo run --quiet --package rule-executor -- --context shipping
```

# Verification

- Exit code: `0`
- Expect json field: `context=shipping`
- Expect json field: `status=passed`
- Expect json field: `failed=0`
- Expect json field: `cases_failed=0`

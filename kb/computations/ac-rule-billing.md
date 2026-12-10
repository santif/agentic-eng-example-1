---
type: Attested Computation
title: "AC-RULE-BILLING Billing business rules"
description: "Deterministic verification of Billing business rules (BR-BIL-001..008) against the production Rust domain crate."
tags: [billing, computation, attestation]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T17:30:00-03:00" }
verified: { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
x-spec-id: AC-RULE-BILLING
x-spec-computation-kind: rule
---

# Specification

Attests Billing business rules against `billing-domain`:

- [BR-BIL-001](../rules/br-bil-001-authorized-amount.md)
- [BR-BIL-002](../rules/br-bil-002-payment-attempt-window.md)
- [BR-BIL-003](../rules/br-bil-003-lapse-of-unpaid-payments.md)
- [BR-BIL-004](../rules/br-bil-004-captured-amount.md)
- [BR-BIL-005](../rules/br-bil-005-capture-within-authorization.md)
- [BR-BIL-006](../rules/br-bil-006-payment-of-a-cancelled-order.md)
- [BR-BIL-007](../rules/br-bil-007-refund-limit.md)
- [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)

# Parameters

- Context scope: `billing` (`8` rules, `29` `# Examples` rows)

# Runtime

- Runtime artifact: `target/debug/rule-executor`
- Runtime artifact: `services/bins/rule-executor/src`
- Runtime artifact: `services/crates/billing-domain/src`

```sh
cargo run --quiet --package rule-executor -- --context billing
```

# Verification

- Exit code: `0`
- Expect json field: `context=billing`
- Expect json field: `status=passed`
- Expect json field: `failed=0`
- Expect json field: `cases_failed=0`

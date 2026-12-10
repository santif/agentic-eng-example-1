---
type: Attested Computation
title: "AC-RULE-NOTIFICATIONS Notifications business rules"
description: "Deterministic verification of Notifications business rules (BR-NTF-001..003) against the production Rust domain crate."
tags: [notifications, computation, attestation]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T17:30:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: AC-RULE-NOTIFICATIONS
x-spec-computation-kind: rule
---

# Specification

Attests Notifications business rules against `notifications-domain`:

- [BR-NTF-001](../rules/br-ntf-001-known-recipient-required.md)
- [BR-NTF-002](../rules/br-ntf-002-cancelled-order-notice-suppression.md)
- [BR-NTF-003](../rules/br-ntf-003-window-wording-against-cut-off.md)

# Parameters

- Context scope: `notifications` (`3` rules, `14` `# Examples` rows)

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
cargo run --quiet --package rule-executor -- --context notifications
```

# Verification

- Exit code: `0`
- Expect json field: `context=notifications`
- Expect json field: `status=passed`
- Expect json field: `failed=0`
- Expect json field: `cases_failed=0`

---
type: Attested Computation
title: "AC-RULE-NOTIFICATIONS Notifications business rules"
description: "Deterministic verification of Notifications business rules (BR-NTF-001..003) against the production Rust domain crate."
tags: [notifications, computation, attestation]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T17:30:00-03:00" }
verified: { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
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

- Runtime artifact: `target/debug/rule-executor`
- Runtime artifact: `services/bins/rule-executor/src`
- Runtime artifact: `services/crates/notifications-domain/src`

```sh
cargo run --quiet --package rule-executor -- --context notifications
```

# Verification

- Exit code: `0`
- Expect json field: `context=notifications`
- Expect json field: `status=passed`
- Expect json field: `failed=0`
- Expect json field: `cases_failed=0`

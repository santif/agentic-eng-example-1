---
type: Attested Computation
title: "AC-RULE-NOTIFICATIONS Notifications business rules"
description: "Deterministic verification of Notifications business rules (BR-NTF-001..003) against the production Rust domain crate."
tags: [notifications, computation, attestation]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T16:50:00-03:00" }
x-spec-id: AC-RULE-NOTIFICATIONS
x-spec-computation-kind: rule
---

# Specification

Attests Notifications business rules against `notifications-domain`:

- [BR-NTF-001](../rules/br-ntf-001-known-recipient-required.md)
- [BR-NTF-002](../rules/br-ntf-002-cancelled-order-notice-suppression.md)
- [BR-NTF-003](../rules/br-ntf-003-window-wording-against-cut-off.md)

# Parameters

- Context scope: `notifications` (`3` rules)

# Runtime

```sh
cargo run --quiet --package rule-executor -- --context notifications
```

# Verification

- Exit code: `0`
- Expect json field: `context=notifications`
- Expect json field: `status=passed`
- Expect json field: `passed=3`
- Expect json field: `failed=0`

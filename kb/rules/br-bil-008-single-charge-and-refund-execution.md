---
type: Business Rule
title: "BR-BIL-008 Single charge and refund execution"
description: "Each order results in at most one capture and each granted refund results in at most one payout, enforced via provider reconciliation."
tags: [billing, payment, idempotence]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-BIL-008
x-spec-rule-kind: behavioral
x-spec-rule-scope: context-wide
---

# Statement

Every [order](../concepts/order.md) must result in at most one payment capture, and every granted [refund](../concepts/refund.md) (identified by [refund reference](../concepts/refund-reference.md)) must result in at most one provider refund payout.

# Explanation

Billing assigns a permanent instruction identifier to every provider call (authorization attempt, void, capture, and each refund payout identified by [refund reference](../concepts/refund-reference.md)). Whenever a provider reply times out, Billing queries the [payment provider](../concepts/payment-provider.md) for the status of that exact instruction identifier until a final reply arrives, guaranteeing single execution across all four provider operations.

# Examples

| Provider operation | Timeout / retry scenario | Required behavior |
| :---- | :---- | :---- |
| Authorize attempt `ATT-1` | Reply times out | Query status of `ATT-1`; issue a second attempt only after `ATT-1` settles as `declined` |
| Capture `CAP-O-1001` | Reply times out | Query status of `CAP-O-1001` until settled; record single capture |
| Void `VOID-O-1001` | Reply times out | Query status of `VOID-O-1001` until settled; record single void |
| Refund `REF-1` | Duplicate `Refund Granted(REF-1)` or timeout | Query status of `REF-1` or observe paid `REF-1`; execute single payout |

# Applies in

[UC-002](../use-cases/uc-002-pay-for-an-order.md) · [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation) · [BIL-R003](../reactions/billing.md#bil-r003-capture-payment) · [BIL-R004](../reactions/billing.md#bil-r004-pay-refund)

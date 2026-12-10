---
type: Business Rule
title: "BR-GEN-001 Repeated requests"
description: "Repeated identical requests preserve domain state and return the recorded outcome for that request, while conflicting request details under an existing request identifier are refused."
tags: [ordering, billing, shipping, general, idempotence]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-GEN-001
x-spec-rule-kind: behavioral
x-spec-rule-scope: context-wide
---

# Statement

A request repeating an earlier committed request from the same requester within the same context under the same [request identifier](../concepts/request-identifier.md) and identical request details must preserve domain state and return the recorded outcome (or current execution status, for an active [UC-002](../use-cases/uc-002-pay-for-an-order.md) attempt) of that single request. A request carrying a previously recorded request identifier with conflicting request details must be refused as a conflict.

# Explanation

Uniqueness of `request identifier` is scoped per authenticated requester within each bounded context. Retryable refusals returned prior to committing an operation (specifically [UC-002](../use-cases/uc-002-pay-for-an-order.md) extension 2a, when Billing awaits `Order Placed`) leave the request identifier available for retry under the same or a fresh identifier. For long-running payment attempts ([UC-002](../use-cases/uc-002-pay-for-an-order.md) extension 4b), repeating the identical request returns the current status of that single attempt (`processing` while awaiting provider reply, or `authorized`/`declined` once settled) while executing one provider instruction only. Commands recording a once-assigned shipment fact ([UC-007](../use-cases/uc-007-dispatch-a-shipment.md), [UC-008](../use-cases/uc-008-report-a-delivery-outcome.md)) identify repeated submissions by [order number](../concepts/order-number.md), and [UC-006](../use-cases/uc-006-pick-a-shipment.md) additionally confirms an identical picking result submitted under a fresh request identifier for a `picked` or `unfulfillable` shipment.

# Examples

| Recorded request | Incoming request | Verdict |
| :---- | :---- | :---- |
| `REQ-100`: `500 g` pears | `REQ-100`: `500 g` pears | original order returned; state preserved |
| `REQ-100`: `500 g` pears | `REQ-100`: `600 g` pears | refused (request identifier conflict) |
| `UC-002` `REQ-200` (attempt `awaiting reply` → `authorized`) | `REQ-200` identical request details | current attempt status returned (`processing`, then `authorized`); single provider instruction |
| `UC-002` `REQ-201` (retryable refusal in extension 2a) | `REQ-201` after `BIL-R001` opens payment | processed normally as a fresh attempt |
| Dispatch `O-1001`, `C-1`, `TRACK-22`, handover `08:30` | Dispatch `O-1001`, `C-1`, `TRACK-22`, handover `08:30` | original acceptance returned; state preserved |
| Dispatch `O-1001`, `C-1`, `TRACK-22`, handover `08:30` | Dispatch `O-1001`, `C-1`, `TRACK-23`, handover `08:30` | refused (dispatch conflict: tracking number) |
| Dispatch `O-1001`, `C-1`, `TRACK-22`, handover `08:30` | Dispatch `O-1001`, `C-1`, `TRACK-22`, handover `08:45` | refused (dispatch conflict: handover timestamp) |

# Applies in

[UC-001](../use-cases/uc-001-place-an-order.md) · [UC-002](../use-cases/uc-002-pay-for-an-order.md) · [UC-003](../use-cases/uc-003-cancel-an-order.md) · [UC-006](../use-cases/uc-006-pick-a-shipment.md) · [UC-007](../use-cases/uc-007-dispatch-a-shipment.md) · [UC-008](../use-cases/uc-008-report-a-delivery-outcome.md) · [UC-009](../use-cases/uc-009-request-a-line-refund.md) · [UC-011](../use-cases/uc-011-add-a-product.md) · [UC-012](../use-cases/uc-012-set-a-product-price.md) · [UC-013](../use-cases/uc-013-change-product-offer-status.md)

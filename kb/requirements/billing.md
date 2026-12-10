---
type: Requirement Set
title: "Billing requirements"
description: "This requirement set specifies the functional requirements for payment opening, authorization attempts, lapsing, capture, voiding, and refund payouts."
tags: [billing, requirement]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
---

# Requirements

| Id | The system must | Use cases / Reactions | Rules |
| :---- | :---- | :---- | :---- |
| FR-BIL-001 | open one payment per placed order in stage `open` for its customer, maximum total, and order cut-off | [BIL-R001](../reactions/billing.md#bil-r001-open-payment) | [BR-BIL-001](../rules/br-bil-001-authorized-amount.md) |
| FR-BIL-002 | allow repeated customer payment attempts while the payment is open, all prior attempts are settled, and Shop time precedes the cut-off | [UC-002](../use-cases/uc-002-pay-for-an-order.md) | [BR-BIL-002](../rules/br-bil-002-payment-attempt-window.md), [BR-GEN-002](../rules/br-gen-002-own-orders-only.md) |
| FR-BIL-003 | return each attempt's exact outcome to the customer: `authorized`, `declined` with [decline reason](../concepts/payment-attempt.md#decline-reason), or `processing` (awaiting provider reply) | [UC-002](../use-cases/uc-002-pay-for-an-order.md) | |
| FR-BIL-004 | reconcile timed-out provider instructions by status inquiry on their permanent instruction identifiers so every authorization, void, capture, and refund executes at most once | [UC-002](../use-cases/uc-002-pay-for-an-order.md), [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation), [BIL-R003](../reactions/billing.md#bil-r003-capture-payment), [BIL-R004](../reactions/billing.md#bil-r004-pay-refund) | [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md) |
| FR-BIL-005 | lapse an open payment at or after its order cut-off once any pending attempt settles as declined while open for payment | [UC-004](../use-cases/uc-004-lapse-an-unpaid-payment.md) | [BR-BIL-003](../rules/br-bil-003-lapse-of-unpaid-payments.md) |
| FR-BIL-006 | capture the finalized order total within the authorized amount (or settle at `0.00`) and release the remaining reservation | [BIL-R003](../reactions/billing.md#bil-r003-capture-payment) | [BR-BIL-004](../rules/br-bil-004-captured-amount.md), [BR-BIL-005](../rules/br-bil-005-capture-within-authorization.md) |
| FR-BIL-007 | close open payments and void authorized payments upon order cancellation | [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation) | [BR-BIL-006](../rules/br-bil-006-payment-of-a-cancelled-order.md) |
| FR-BIL-008 | pay every granted refund once from captured funds (holding refunds arriving while capture awaits provider settlement) within the captured amount limit | [BIL-R004](../reactions/billing.md#bil-r004-pay-refund), [BIL-R003](../reactions/billing.md#bil-r003-capture-payment) | [BR-BIL-007](../rules/br-bil-007-refund-limit.md), [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md) |
| FR-BIL-009 | confine [payment method](../concepts/payment-method.md) tokens and provider-internal data exclusively to Billing | [UC-002](../use-cases/uc-002-pay-for-an-order.md) | |

---
type: Overview
title: "Order journey"
description: "This overview specifies cross-context event routing, lifecycle stage transitions for all subjects, cross-context timing scenarios, cut-off boundaries, and consistency guarantees."
tags: [ordering, billing, shipping, lifecycle]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:30:00-03:00" }
---

# Nominal execution sequence

Solid arrows denote actor requests; dashed arrows denote asynchronous [business events](../events/index.md).

```mermaid
sequenceDiagram
    actor C as Customer
    participant O as Ordering
    participant B as Billing
    participant S as Shipping
    actor P as Picker
    actor K as Carrier
    C->>O: place order (UC-001)
    O-->>B: Order Placed
    C->>B: pay for order (UC-002)
    B-->>O: Payment Authorized
    O-->>S: Order Confirmed
    Note over O,S: order cut-off reached (20:00 eve of delivery)
    P->>S: record picking result (UC-006)
    S-->>O: Shipment Picked
    O-->>B: Order Total Finalized
    B-->>O: Payment Captured
    K->>S: confirm handover with tracking number (UC-007)
    S-->>O: Shipment Dispatched
    K->>S: report delivery (UC-008)
    S-->>O: Shipment Delivered
```

# Event routing matrix

| Event | Announced by | Consumed by | Reaction / Component | Effect |
| :---- | :---- | :---- | :---- | :---- |
| [Order Placed](../events/ordering.md#order-placed) | Ordering | Billing | [BIL-R001](../reactions/billing.md#bil-r001-open-payment) | Opens payment in stage `open` |
| [Order Placed](../events/ordering.md#order-placed) | Ordering | Notifications | [FR-NTF-001](../requirements/notifications.md) | Sends awaiting-payment notice; retains customer e-mail and cut-off; flushes any waiting notices |
| [Payment Authorized](../events/billing.md#payment-authorized) | Billing | Ordering | [ORD-R001](../reactions/ordering.md#ord-r001-confirm-order) | Confirms order when stage is `awaiting payment` |
| [Payment Declined](../events/billing.md#payment-declined) | Billing | Ordering | [ORD-R008](../reactions/ordering.md#ord-r008-record-billing-fact) | Updates customer tracking view in Billing emission order |
| [Payment Declined](../events/billing.md#payment-declined) | Billing | Notifications | [FR-NTF-002](../requirements/notifications.md) | Sends decline notice with retained cut-off (or post-cut-off outcome wording) while order stays active prior to recording `Order Cancelled` |
| [Payment Lapsed](../events/billing.md#payment-lapsed) | Billing | Ordering | [ORD-R002](../reactions/ordering.md#ord-r002-cancel-lapsed-payment-order) | Cancels order with reason `payment lapsed` |
| [Order Confirmed](../events/ordering.md#order-confirmed) | Ordering | Shipping | [SHP-R001](../reactions/shipping.md#shp-r001-create-shipment) | Creates shipment in stage `awaiting picking` |
| [Order Confirmed](../events/ordering.md#order-confirmed) | Ordering | Notifications | [FR-NTF-003](../requirements/notifications.md) | Sends confirmation notice |
| [Order Cancelled](../events/ordering.md#order-cancelled) | Ordering | Billing | [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation) | Closes open payment or voids authorized payment |
| [Order Cancelled](../events/ordering.md#order-cancelled) | Ordering | Shipping | [SHP-R002](../reactions/shipping.md#shp-r002-cancel-shipment-before-handover) | Cancels awaiting-picking or picked shipment prior to carrier handover; escalates post-handover shipment |
| [Order Cancelled](../events/ordering.md#order-cancelled) | Ordering | Notifications | [FR-NTF-004](../requirements/notifications.md) | Sends cancellation notice |
| [Shipment Picked](../events/shipping.md#shipment-picked) | Shipping | Ordering | [ORD-R004](../reactions/ordering.md#ord-r004-finalize-order-total) | Computes final line amounts and final total; marks order `finalized` |
| [Shipment Unfulfillable](../events/shipping.md#shipment-unfulfillable) | Shipping | Ordering | [ORD-R003](../reactions/ordering.md#ord-r003-cancel-unfulfillable-order) | Cancels order with reason `shipment unfulfillable` |
| [Order Total Finalized](../events/ordering.md#order-total-finalized) | Ordering | Billing | [BIL-R003](../reactions/billing.md#bil-r003-capture-payment) | Captures final total, releases remainder, executes held refunds |
| [Order Total Finalized](../events/ordering.md#order-total-finalized) | Ordering | Notifications | [FR-NTF-005](../requirements/notifications.md) | Sends finalized total and picked quantities notice |
| [Payment Captured](../events/billing.md#payment-captured) | Billing | Ordering | [ORD-R008](../reactions/ordering.md#ord-r008-record-billing-fact) | Updates customer tracking view |
| [Payment Voided](../events/billing.md#payment-voided) | Billing | Ordering | [ORD-R008](../reactions/ordering.md#ord-r008-record-billing-fact) | Updates customer tracking view |
| [Shipment Dispatched](../events/shipping.md#shipment-dispatched) | Shipping | Ordering | [ORD-R005](../reactions/ordering.md#ord-r005-record-dispatch) | Marks order `dispatched` with carrier, tracking number, and handover timestamp |
| [Shipment Dispatched](../events/shipping.md#shipment-dispatched) | Shipping | Notifications | [FR-NTF-006](../requirements/notifications.md) | Sends dispatch notice with tracking number exclusively while order stays active prior to recording `Order Cancelled` |
| [Shipment Delivered](../events/shipping.md#shipment-delivered) | Shipping | Ordering | [ORD-R006](../reactions/ordering.md#ord-r006-record-delivery) | Marks order `delivered` with delivery timestamp |
| [Shipment Delivered](../events/shipping.md#shipment-delivered) | Shipping | Notifications | [FR-NTF-007](../requirements/notifications.md) | Sends delivery notice exclusively while order stays active prior to recording `Order Cancelled` |
| [Delivery Failed](../events/shipping.md#delivery-failed) | Shipping | Ordering | [ORD-R007](../reactions/ordering.md#ord-r007-record-delivery-failure) | Marks order `undelivered`; grants delivery refund when due; announces `Order Undelivered` |
| [Order Undelivered](../events/ordering.md#order-undelivered) | Ordering | Notifications | [FR-NTF-008](../requirements/notifications.md) | Sends failed-delivery notice with Ordering refund decision |
| [Refund Granted](../events/ordering.md#refund-granted) | Ordering | Billing | [BIL-R004](../reactions/billing.md#bil-r004-pay-refund) | Pays refund from captured payment (or holds while capture awaits provider settlement) |
| [Payment Refunded](../events/billing.md#payment-refunded) | Billing | Ordering | [ORD-R009](../reactions/ordering.md#ord-r009-record-refund-payout) | Transitions refund to `paid` and recomputes cumulative refunded total from unique paid refunds |
| [Payment Refunded](../events/billing.md#payment-refunded) | Billing | Notifications | [FR-NTF-009](../requirements/notifications.md) | Sends refund payout notice |

Every decision coordination path passes through Ordering (Billing and Shipping never exchange events with each other), while [Notifications](../contexts/notifications.md) consumes events published by Ordering, Billing, and Shipping without announcing events of its own.

# Lifecycle stage tables

## Order stages ([Ordering](../contexts/ordering.md))

| Source stage | Target stage | Trigger |
| :---- | :---- | :---- |
| Initial | `awaiting payment` | Customer places order ([UC-001](../use-cases/uc-001-place-an-order.md)) |
| `awaiting payment` | `confirmed` | Ordering handles [Payment Authorized](../events/billing.md#payment-authorized) ([ORD-R001](../reactions/ordering.md#ord-r001-confirm-order)) |
| `awaiting payment` | `cancelled` | Customer cancels ([UC-003](../use-cases/uc-003-cancel-an-order.md)) or Ordering handles [Payment Lapsed](../events/billing.md#payment-lapsed) ([ORD-R002](../reactions/ordering.md#ord-r002-cancel-lapsed-payment-order)) |
| `confirmed` | `cancelled` | Customer cancels strictly prior to cut-off ([UC-003](../use-cases/uc-003-cancel-an-order.md)) or Ordering handles [Shipment Unfulfillable](../events/shipping.md#shipment-unfulfillable) ([ORD-R003](../reactions/ordering.md#ord-r003-cancel-unfulfillable-order)) |
| `confirmed` | `finalized` | Ordering handles [Shipment Picked](../events/shipping.md#shipment-picked) ([ORD-R004](../reactions/ordering.md#ord-r004-finalize-order-total)) |
| `finalized` | `dispatched` | Ordering handles [Shipment Dispatched](../events/shipping.md#shipment-dispatched) ([ORD-R005](../reactions/ordering.md#ord-r005-record-dispatch)) |
| `dispatched` | `delivered` | Ordering handles [Shipment Delivered](../events/shipping.md#shipment-delivered) ([ORD-R006](../reactions/ordering.md#ord-r006-record-delivery)) |
| `dispatched` | `undelivered` | Ordering handles [Delivery Failed](../events/shipping.md#delivery-failed) ([ORD-R007](../reactions/ordering.md#ord-r007-record-delivery-failure)) |

Terminal stages: `delivered`, `undelivered`, `cancelled`.

## Payment stages ([Billing](../contexts/billing.md))

| Source stage | Target stage | Trigger |
| :---- | :---- | :---- |
| Initial | `open` | Billing handles [Order Placed](../events/ordering.md#order-placed) ([BIL-R001](../reactions/billing.md#bil-r001-open-payment)) |
| `open` | `authorized` | Payment provider authorizes an attempt ([UC-002](../use-cases/uc-002-pay-for-an-order.md), post-cut-off settlement of an active attempt awaiting payment in [UC-004](../use-cases/uc-004-lapse-an-unpaid-payment.md) extension 1a, or late provider reply on a pending cancellation in [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation)) |
| `open` | `lapsed` | Cut-off passes while payment stays open for payment and all prior attempts settled as `declined` ([UC-004](../use-cases/uc-004-lapse-an-unpaid-payment.md)) |
| `open` | `closed` | Billing handles [Order Cancelled](../events/ordering.md#order-cancelled) once all attempts settle as `declined` ([BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation)) |
| `authorized` | `captured` | Billing handles [Order Total Finalized](../events/ordering.md#order-total-finalized) ([BIL-R003](../reactions/billing.md#bil-r003-capture-payment)) |
| `authorized` | `voided` | Billing handles [Order Cancelled](../events/ordering.md#order-cancelled), including immediate void following late `authorized` reply on a pending cancellation ([BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation)) |

Terminal stages: `captured`, `lapsed`, `closed`, `voided`. A `captured` payment processes granted refunds up to its [captured amount](../concepts/payment.md#captured-amount), increasing its [refunded amount](../concepts/payment.md#refunded-amount) while staying in stage `captured`.

## Payment attempt stages ([Billing](../contexts/billing.md))

| Source stage | Target stage | Trigger |
| :---- | :---- | :---- |
| Initial | `awaiting reply` | Customer initiates attempt ([UC-002](../use-cases/uc-002-pay-for-an-order.md)) |
| `awaiting reply` | `authorized` | Provider returns authorization |
| `awaiting reply` | `declined` | Provider returns decline with [decline reason](../concepts/payment-attempt.md#decline-reason) |

Terminal stages: `authorized`, `declined`.

## Shipment stages ([Shipping](../contexts/shipping.md))

| Source stage | Target stage | Trigger |
| :---- | :---- | :---- |
| Initial | `awaiting picking` | Shipping handles [Order Confirmed](../events/ordering.md#order-confirmed) ([SHP-R001](../reactions/shipping.md#shp-r001-create-shipment)) |
| `awaiting picking` | `picked` | Picker records a picking result with at least one positive picked quantity ([UC-006](../use-cases/uc-006-pick-a-shipment.md)) |
| `awaiting picking` | `unfulfillable` | Picker records a picking result with `0` on every line ([UC-006](../use-cases/uc-006-pick-a-shipment.md)) |
| `awaiting picking` | `cancelled` | Shipping handles [Order Cancelled](../events/ordering.md#order-cancelled) ([SHP-R002](../reactions/shipping.md#shp-r002-cancel-shipment-before-handover)) |
| `picked` | `cancelled` | Shipping handles [Order Cancelled](../events/ordering.md#order-cancelled) prior to carrier handover ([SHP-R002](../reactions/shipping.md#shp-r002-cancel-shipment-before-handover)) |
| `picked` | `dispatched` | Carrier confirms collection with tracking number and handover timestamp ([UC-007](../use-cases/uc-007-dispatch-a-shipment.md)) |
| `dispatched` | `delivered` | Dispatching carrier reports delivery ([UC-008](../use-cases/uc-008-report-a-delivery-outcome.md)) |
| `dispatched` | `delivery failed` | Dispatching carrier reports delivery failure ([UC-008](../use-cases/uc-008-report-a-delivery-outcome.md)) |

Terminal stages: `delivered`, `delivery failed`, `unfulfillable`, `cancelled`.

## Refund stages ([Ordering](../contexts/ordering.md) and [Billing](../contexts/billing.md))

| Source stage | Target stage | Trigger |
| :---- | :---- | :---- |
| Initial | `granted` | Ordering grants a delivery refund ([ORD-R007](../reactions/ordering.md#ord-r007-record-delivery-failure)) or line refund ([UC-009](../use-cases/uc-009-request-a-line-refund.md)) |
| `granted` | `paid` | Billing executes payout ([BIL-R004](../reactions/billing.md#bil-r004-pay-refund)) and Ordering handles [Payment Refunded](../events/billing.md#payment-refunded) ([ORD-R009](../reactions/ordering.md#ord-r009-record-refund-payout)) |

Terminal stage: `paid`.

## Product offer states ([Ordering](../contexts/ordering.md))

| Source status | Target status | Trigger |
| :---- | :---- | :---- |
| Initial | `on offer` | Merchandiser adds product ([UC-011](../use-cases/uc-011-add-a-product.md)) |
| `on offer` | `withdrawn` | Merchandiser withdraws product ([UC-013](../use-cases/uc-013-change-product-offer-status.md)) |
| `withdrawn` | `on offer` | Merchandiser returns product to offer ([UC-013](../use-cases/uc-013-change-product-offer-status.md)) |

Reaffirming the current offer status (`on offer` to `on offer`, or `withdrawn` to `withdrawn`) under [UC-013](../use-cases/uc-013-change-product-offer-status.md) succeeds while preserving state.

# Cross-context timing scenarios

Every scenario below respects emission-order delivery and application per emitter and order number ([FR-GEN-011](../requirements/general.md#contexts-and-announcements)) and specifies the resulting states, announced events, and customer view across Ordering, Billing, Shipping, and Notifications under concurrent commands, provider latency, and cross-context delivery timing:

| Scenario | Initial state | Commercial event times | Context reception and provider settlement | Resulting states, events, and customer view |
| :---- | :---- | :---- | :---- | :---- |
| Cancel vs authorize race (late authorization after cancel) | Order `awaiting payment`, Payment `open` (attempt awaiting reply) | `UC-003` cancel at `19:58`; provider authorizes at `19:59` | `Order Cancelled` reaches Billing at `19:58:30` (records pending cancellation); provider reply `authorized` settles at `19:59` | Billing runs `open` → `authorized` (announces `Payment Authorized`) → `voided` (announces `Payment Voided`); `ORD-R001` preserves `cancelled`; customer charge `0.00`; `UC-010` displays `voided` |
| Cancel vs authorize race (authorization before cancel arrives) | Order `awaiting payment`, Payment `open` (attempt awaiting reply) | `UC-002` authorizes at `19:58`; `UC-003` cancel at `19:58:30` | `Payment Authorized` reaches Ordering at `19:59` after `UC-003`; `Order Cancelled` reaches Billing at `19:59` | Order `cancelled` (`customer request`), Payment `voided` (`Payment Voided` announced); Ordering stops at `cancelled`, whereas Shipping activates exclusively upon `Order Confirmed` |
| Cancel vs cut-off with pending decline | Payment `open` (attempt awaiting reply with pending cancellation) | `UC-003` cancel at `19:59`; cut-off passes at `20:00` | `Order Cancelled` reached Billing at `19:59:30`; provider replies `declined` at `20:01` | `BIL-R002` owns settlement exclusively ([BR-BIL-006](../rules/br-bil-006-payment-of-a-cancelled-order.md)): Payment transitions to `closed` announcing `—` (`UC-004` preserves state); Order stays `cancelled` (`customer request`); `UC-010` displays `closed at 0.00` |
| Cancel at 19:59 vs lapse at 20:00 (all attempts settled) | Order `awaiting payment`, Payment `open` (awaiting attempts, prior attempts `declined`) | `UC-003` cancel at `19:59`; `UC-004` runs at `20:00` | Order A: `Order Cancelled` reaches Billing at `19:59:30` → Payment `closed` (`—`). Order B: `UC-004` lapses Payment at `20:00` (`Payment Lapsed`) prior to `Order Cancelled` reaching Billing at `20:01` → Payment `lapsed` | In both arrival orders: Order `cancelled` (`customer request`), customer settlement `0.00`, and `UC-010` displays `closed at 0.00`; Billing internal terminal stage is `closed` (Order A) or `lapsed` (Order B), both bounded under [FR-GEN-009](../requirements/general.md#contexts-and-announcements) |
| Cancel vs picking before handover (`pick → cancel → handover`) | Order `confirmed`, Shipment `awaiting picking` | `UC-003` cancel at `19:59`; `UC-006` pick at `20:00`; `UC-007` handover attempt at `20:02` (with `handover timestamp = 20:02` after cancel) | `Order Cancelled` reaches Shipping at `20:01` prior to physical handover | Order `cancelled`, Payment `voided`, Shipment `cancelled` (from `picked`, retaining picking result and `picking timestamp`); picker returns produce to stock; customer charge `0.00` |
| Physical handover prior to cancel with delayed `UC-007` confirmation (`pick → physical handover → cancel → delayed UC-007`) | Order `confirmed`, Shipment `awaiting picking` | `UC-003` cancel at `19:59`; `UC-006` pick at `20:00`; physical handover at `20:01`; delayed `UC-007` received at `20:05` with `handover timestamp = 20:01` | `Order Cancelled` reaches Shipping at `20:02` while shipment stands `picked`; `UC-007` arrives at `20:05` satisfying [BR-SHP-015](../rules/br-shp-015-dispatch-handover-timestamp.md) | `SHP-R002` transitions shipment to terminal `cancelled` (from `picked`) at `20:02`; delayed `UC-007` at `20:05` preserves `cancelled`, logs carrier, tracking number, and `handover timestamp` in an operational escalation record, escalates to manual parcel recovery ([UC-007](../use-cases/uc-007-dispatch-a-shipment.md) extension 3d), and announces `—`; Order stays `cancelled`, Payment `voided`, customer charge `0.00` |
| Cancel vs dispatch after recorded handover (`pick → handover → cancel`) | Order `confirmed`, Shipment `awaiting picking` | `UC-003` cancel at `19:59`; `UC-006` pick at `20:00`; `UC-007` handover recorded at `20:01` | `Order Cancelled` reaches Shipping at `20:02` after `UC-007`; `Shipment Dispatched` reaches Ordering at `20:02` | Order stays `cancelled` (`ORD-R005` preserves stage; customer charge `0.00`); Payment `voided`; Shipment preserves `dispatched` and escalates to manual parcel recovery ([SHP-R002](../reactions/shipping.md#shp-r002-cancel-shipment-before-handover)). Notifications permutation 1 (`Order Cancelled` reaches Notifications prior to `Shipment Dispatched`/`Shipment Delivered`): sends exclusively the cancellation notice ([FR-NTF-004](../requirements/notifications.md), [FR-NTF-006](../requirements/notifications.md), [FR-NTF-007](../requirements/notifications.md)). Notifications permutation 2 (`Shipment Dispatched` or `Shipment Delivered` reaches Notifications prior to `Order Cancelled`): sends the active dispatch/delivery notice, then sends the cancellation notice superseding earlier fulfillment notices ([FR-NTF-004](../requirements/notifications.md)) |
| Refund granted while capture awaits provider settlement | Payment `authorized` (capture in progress); `Order Total Finalized` committed durable capture instruction that timed out at provider | `UC-008` failed delivery (`parcel lost`) at `11:20`; `ORD-R007` emits `Refund Granted` at `11:21` | `Refund Granted` reaches Billing at `11:21` while `BIL-R003` capture reconciliation awaits provider confirmation; provider confirms capture at `11:22` | `BIL-R004` holds refund on `authorized` (capture in progress) payment; `BIL-R003` settles capture (`captured`, `Payment Captured`), moves held refund to pending payout, executes provider payout (`Payment Refunded`), and `ORD-R009` marks refund `paid` |
| Two refunds settling in reverse reference order | Order `delivered`; `REF-1` (`1.09`) granted at `09:00`, `REF-2` (`17.80`) granted at `09:01` | Provider settles `REF-2` at `09:02` before `REF-1` (timed out and reconciled via provider status inquiry at `09:03`) | Billing emits `Payment Refunded(REF-2, 17.80)` at `09:02` and `Payment Refunded(REF-1, 1.09)` at `09:03`; Ordering applies them in emission order | Both refunds `paid`; customer view cumulative refunded amount equals `18.89` (exact sum across unique `paid` references in `ORD-R009`) |
| Zero final total with lost parcel | Order `confirmed` (`50 g` weighed product at `0.01`/kg + `1 piece` unit product at `40.00`/piece = `40.00` estimated, `0.00` delivery fee; [BR-ORD-016](../rules/br-ord-016-final-total.md)) | `UC-006` picks `1 g` and `0 pieces` at `07:40`; `UC-007` handover at `08:30`; `UC-008` `parcel lost` at `11:20` | `Shipment Picked` → `Shipment Dispatched` → `Delivery Failed(parcel lost)` in emission order | Final total `0.00`; Payment `captured` (`0.00` captured, `40.00` released); Order `undelivered`; `ORD-R007` announces exclusively `Order Undelivered` reporting `0.00` refund due |

# Cut-off boundary

One timestamp ([order cut-off](../concepts/order-cut-off.md), `20:00` Shop time on the day preceding delivery) governs three core context decisions. Each bounded context evaluates the cut-off locally using its own clock in [Shop time](../concepts/order-cut-off.md#shop-time):

| Strictly prior to cut-off (`now < cut-off`) | At or after cut-off (`now >= cut-off`) | Context | Rules |
| :---- | :---- | :---- | :---- |
| Order placement and customer cancellation permitted | Placement and customer cancellation refused | Ordering | [BR-ORD-008](../rules/br-ord-008-placement-before-cut-off.md), [BR-ORD-018](../rules/br-ord-018-customer-cancellation.md) |
| Payment attempts permitted while payment is open | Open payments staying open for payment with all prior attempts settled as `declined` lapse | Billing | [BR-BIL-002](../rules/br-bil-002-payment-attempt-window.md), [BR-BIL-003](../rules/br-bil-003-lapse-of-unpaid-payments.md) |
| Picking refused; picking list holds eligible post-cut-off shipments only | Shipment eligible for picking list and picking | Shipping | [BR-SHP-002](../rules/br-shp-002-picking-after-cut-off.md) |

# Consistency guarantees

- **Immediate consistency (single context):** Rules with scope `value`, `structure`, `transition`, and `context-wide` hold at every committed state inside one context.
- **Emission-order delivery and application (single emitter):** Events emitted by one context for the same order number are delivered to and applied by consuming contexts in emission order ([FR-GEN-011](../requirements/general.md#contexts-and-announcements)).
- **Eventual convergence (cross-context):** Rules with scope `cross-context` converge to identical commercial order outcome, customer monetary settlement, refund totals, and consolidated customer view across arrival orders among distinct emitters and concurrent local commands, within the bounded context-internal stage differences specified in [FR-GEN-009](../requirements/general.md#contexts-and-announcements).

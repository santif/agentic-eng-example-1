# Attested Computations

Deterministic OKF v0.3 Attested Computations executed against the production Rust build and verified by the non-LLM attester (`specctl attest verify`, see [ADR-0010](../decisions/adr-0010-deterministic-attested-computations.md)).

## Rule computations

- [AC-RULE-ORDERING](ac-rule-ordering.md) - Deterministic verification of general and Ordering business rules (BR-GEN-001..002, BR-ORD-001..027) against the production Rust domain crate.
- [AC-RULE-BILLING](ac-rule-billing.md) - Deterministic verification of Billing business rules (BR-BIL-001..008) against the production Rust domain crate.
- [AC-RULE-SHIPPING](ac-rule-shipping.md) - Deterministic verification of Shipping business rules (BR-SHP-001..015) against the production Rust domain crate.
- [AC-RULE-NOTIFICATIONS](ac-rule-notifications.md) - Deterministic verification of Notifications business rules (BR-NTF-001..003) against the production Rust domain crate.

## Scenario computations

- [AC-SCENARIO-WORKED-EXAMPLE](ac-scenario-worked-example.md) - Deterministic end-to-end Hurl scenario verifying the complete worked-example order journey across gateways, workers, provider simulator, and Mailpit.
- [AC-SCENARIO-CANCELLATION-LAPSE](ac-scenario-cancellation-lapse.md) - Deterministic Hurl scenario verifying pre-cut-off customer cancellation with voiding/notice suppression and post-cut-off automated payment lapse.
- [AC-SCENARIO-UNFULFILLABLE-FAILURE](ac-scenario-unfulfillable-failure.md) - Deterministic Hurl scenario verifying all-zero unfulfillable picking cancellation and delivery failures with and without automatic delivery refunds.
- [AC-SCENARIO-EDGE-IDEMPOTENCE](ac-scenario-edge-idempotence.md) - Deterministic Hurl scenario verifying gateway JWT/role enforcement, header sanitization, Idempotency-Key replay/conflict, malformed input refusals, and catalogue updates.
- [AC-SCENARIO-PROVIDER-RECONCILIATION](ac-scenario-provider-reconciliation.md) - Deterministic Hurl scenario scripting provider 503 unavailability and verifying scheduler inquiry reconciliation without duplicate charges.
- [AC-SCENARIO-DELIVERY-NOTE](ac-scenario-delivery-note.md) - Deterministic Hurl scenario verifying optional delivery note validation (BR-ORD-027), null-equals-omitted idempotence (BR-GEN-001), Unicode code-point and NBSP persistence across PostgreSQL, Order Confirmed propagation to Shipping, and picking list display (UC-005).

## Race and fault computations

- [AC-RACE-CANCEL-VS-AUTHORIZE](ac-race-cancel-vs-authorize.md) - Deterministic container-control race verifying cross-context convergence when customer cancellation and payment authorization overlap across paused workers.
- [AC-RACE-WORKER-CRASH-REDELIVERY](ac-race-worker-crash-redelivery.md) - Deterministic container-control race verifying zero lost events and single shipment creation when shipping-worker is killed mid-flight and restarted.
- [AC-RACE-PROVIDER-OUTAGE](ac-race-provider-outage.md) - Deterministic container-control race pausing payment-provider-sim during capture and verifying scheduler recovery to a single capture.
- [AC-RACE-PROVIDER-EXPIRY-CONFLICT](ac-race-provider-expiry-conflict.md) - Deterministic container-control race verifying ADR-0007 404 expiry closure without waiting for cut-off, 409 conflict reconciliation, and capture-failed preservation of UC-010 status.
- [AC-RACE-HELD-REFUND-CAPTURE](ac-race-held-refund-capture.md) - Deterministic container-control race verifying a Refund Granted arriving while capture is pending is held and automatically paid out once capture settles.
- [AC-RACE-NOTIFICATIONS-ORDERING-DLQ](ac-race-notifications-ordering-dlq.md) - Deterministic live-bus race verifying out-of-order waiting news buffering, duplicate event deduplication, and malformed poison dead-lettering in Notifications.
- [AC-RACE-CANCEL-VS-LAPSE](ac-race-cancel-vs-lapse.md) - Deterministic container-control race verifying cancel vs lapse convergence in both orders and confirming post-cut-off authorization without pending cancellation.

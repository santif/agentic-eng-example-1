# Update Log

## 2026-12-10

- Tightened `ADR-0007`, `edge-and-adapters.md`, `UC-002`, `UC-003`, `UC-004`, and `payment-attempt.md`: fixed `provider_request_ttl = 60s` and `clock_skew_margin = 10s`, closed `404` attempts immediately after `valid_until + clock_skew_margin` without waiting for cut-off, restricted post-cut-off `authorized` voiding to `cancellation_pending = true`, closed `400`/`401`/`422` `authorize` failures as `declined` with escalation, required `GET /instructions/{id}` reconciliation on `409`, and ordered `UC-003` stage checks ahead of cut-off.
- Completed payment provider failure semantics in `ADR-0007`, `edge-and-adapters.md`, `UC-002`, and `BIL-R003`: mandatory `valid_until` expiry on `authorize` preventing delayed `PUT` holds after `404`, atomic remainder release on `capture` (`VOID-<order>` for `0.00` totals), and escalation handling for permanent provider refusals and `409 instruction-conflict`.
- Added ADR-0011 fixing `Europe/London` Shop time zone, DST handling, and UTC wire format; completed payment provider contract (`VOID-<order>`, `404 instruction-unknown`, `UC-002` `Unavailable` extension 4c); refined `FR-GEN-009` convergence scope, `ADR-0003` positional line ordering, `BIL-R004` escalation on `authorized` refund refusal, `ADR-0006` dead-letter boundary, and `Notifications` cross-references (`NTF-R001` applying `BR-NTF-003`).
- Authored the complete OKF v0.3 knowledge bundle covering four bounded contexts (Ordering, Billing, Shipping, Notifications), 36 noun concepts, 54 business rules, 13 use cases, 24 reactions, 17 events, 5 requirement sets, 5 design guides, and 10 architecture decisions.
- Bootstrapped the OKF v0.3 knowledge bundle manifest and local conventions under `kb/`.

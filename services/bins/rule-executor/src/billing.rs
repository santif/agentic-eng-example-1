//! Deterministic Billing business rule example verification (BR-BIL-001..008, 29 rows).
//! @implements ADR-0010, BR-BIL-001, BR-BIL-002, BR-BIL-003, BR-BIL-004, BR-BIL-005, BR-BIL-006, BR-BIL-007, BR-BIL-008

use billing_domain::payment::{
    self, AttemptRefusal, BillingEvent, EscalationKind, PaymentStage, ProviderInstruction,
    ProviderReply,
};

use crate::{RuleOutcome, ensure, rule, ts};

fn open_2491() -> payment::Payment {
    payment::open_payment(
        "O-1001".to_owned(),
        "CUST-1".to_owned(),
        2491,
        ts("2026-03-03T20:00:00Z"),
    )
}

fn authorized_2491() -> payment::Payment {
    let p = open_2491();
    let (awaiting, _) =
        payment::initiate_attempt(Some(&p), "CUST-1", "pm-1", ts("2026-03-02T10:16:00Z"), 60)
            .expect("initiate");
    payment::settle_attempt_reply(
        &awaiting,
        &ProviderReply::Accepted,
        ts("2026-03-02T10:16:01Z"),
        10,
    )
    .payment
}

fn captured_2379() -> payment::Payment {
    let auth = authorized_2491();
    let cap_dec = payment::start_capture(&auth, 2379, ts("2026-03-04T07:40:00Z"));
    payment::settle_capture_reply(
        &cap_dec.payment,
        &ProviderReply::Accepted,
        ts("2026-03-04T07:40:01Z"),
    )
    .payment
}

pub(crate) fn run_rules() -> Vec<RuleOutcome> {
    vec![
        // BR-BIL-001: 2 rows
        rule("BR-BIL-001", |r| {
            r.row(1, "| `24.91` | `24.91` | allowed |", || {
                let p = open_2491();
                let (_, instr) = payment::initiate_attempt(
                    Some(&p),
                    "CUST-1",
                    "pm-1",
                    ts("2026-03-02T10:16:00Z"),
                    60,
                )
                .map_err(|e| format!("{e:?}"))?;
                ensure!(
                    matches!(
                        instr,
                        ProviderInstruction::Authorize {
                            amount_cents: 2491,
                            ..
                        }
                    ),
                    "authorization instruction must carry exact maximum total 2491"
                );
                Ok(())
            });
            r.row(2, "| `24.91` | `24.71` | refused |", || {
                let p = open_2491();
                let (_, instr) = payment::initiate_attempt(
                    Some(&p),
                    "CUST-1",
                    "pm-1",
                    ts("2026-03-02T10:16:00Z"),
                    60,
                )
                .map_err(|e| format!("{e:?}"))?;
                let amount = match instr {
                    ProviderInstruction::Authorize { amount_cents, .. } => amount_cents,
                    _ => 0,
                };
                ensure!(
                    amount != 2471 && amount == p.maximum_total_cents,
                    "initiate_attempt can never authorize estimated total 2471 instead of maximum 2491"
                );
                Ok(())
            });
        }),
        // BR-BIL-002: 4 rows
        rule("BR-BIL-002", |r| {
            r.row(
                1,
                "| `open` | All `declined` | `19:59` (`< 20:00`) | allowed |",
                || {
                    let p = open_2491();
                    let (aw, _) = payment::initiate_attempt(
                        Some(&p),
                        "CUST-1",
                        "pm-1",
                        ts("2026-03-02T10:16:00Z"),
                        60,
                    )
                    .map_err(|e| format!("{e:?}"))?;
                    let declined = payment::settle_attempt_reply(
                        &aw,
                        &ProviderReply::Declined("insufficient funds".to_owned()),
                        ts("2026-03-02T10:16:01Z"),
                        10,
                    )
                    .payment;
                    ensure!(
                        payment::initiate_attempt(
                            Some(&declined),
                            "CUST-1",
                            "pm-2",
                            ts("2026-03-03T19:59:00Z"),
                            60,
                        )
                        .is_ok(),
                        "open after prior declined before cut-off must be allowed"
                    );
                    Ok(())
                },
            );
            r.row(2, "| `open` | One in `awaiting reply` | `19:59` (`< 20:00`) | refused (attempt already in progress) |", || {
                let p = open_2491();
                let (aw, _) = payment::initiate_attempt(
                    Some(&p),
                    "CUST-1",
                    "pm-1",
                    ts("2026-03-03T19:58:00Z"),
                    60,
                )
                .map_err(|e| format!("{e:?}"))?;
                ensure!(
                    payment::initiate_attempt(
                        Some(&aw),
                        "CUST-1",
                        "pm-2",
                        ts("2026-03-03T19:59:00Z"),
                        60,
                    ) == Err(AttemptRefusal::EarlierAttemptAwaitingReply),
                    "attempt in progress must refuse concurrent attempt"
                );
                Ok(())
            });
            r.row(
                3,
                "| `open` | All `declined` | `20:00` (`>= 20:00`) | refused (cut-off reached) |",
                || {
                    let p = open_2491();
                    ensure!(
                        matches!(
                            payment::initiate_attempt(
                                Some(&p),
                                "CUST-1",
                                "pm-1",
                                ts("2026-03-03T20:00:00Z"),
                                60,
                            ),
                            Err(AttemptRefusal::OrderCutOffReached(_))
                        ),
                        "at exact cut-off 20:00 must refuse"
                    );
                    Ok(())
                },
            );
            r.row(4, "| `authorized` | One `authorized` | `19:59` (`< 20:00`) | refused (payment already authorized) |", || {
                let auth = authorized_2491();
                ensure!(
                    payment::initiate_attempt(
                        Some(&auth),
                        "CUST-1",
                        "pm-2",
                        ts("2026-03-03T19:59:00Z"),
                        60,
                    ) == Err(AttemptRefusal::PaymentClosedToAttempts("authorized")),
                    "already authorized must refuse"
                );
                Ok(())
            });
        }),
        // BR-BIL-003: 5 rows
        rule("BR-BIL-003", |r| {
            r.row(
                1,
                "| `open`, all attempts settled (awaiting payment) | — | `lapsed` |",
                || {
                    let p = open_2491();
                    let dec = payment::lapse(&p, ts("2026-03-03T20:00:00Z"));
                    ensure!(
                        dec.payment.stage == PaymentStage::Lapsed
                            && dec
                                .events
                                .iter()
                                .any(|e| matches!(e, BillingEvent::PaymentLapsed { .. })),
                        "open settled at cut-off -> Lapsed"
                    );
                    Ok(())
                },
            );
            r.row(2, "| `open`, one attempt in `awaiting reply` (awaiting payment) | `authorized` | `authorized` |", || {
                let p = open_2491();
                let (aw, _) = payment::initiate_attempt(
                    Some(&p),
                    "CUST-1",
                    "pm-1",
                    ts("2026-03-03T19:59:59Z"),
                    60,
                )
                .map_err(|e| format!("{e:?}"))?;
                let dec = payment::settle_attempt_reply(
                    &aw,
                    &ProviderReply::Accepted,
                    ts("2026-03-03T20:00:00Z"),
                    10,
                );
                ensure!(
                    dec.payment.stage == PaymentStage::Authorized,
                    "awaiting reply -> authorized at cut-off stays Authorized"
                );
                Ok(())
            });
            r.row(3, "| `open`, one attempt in `awaiting reply` (awaiting payment) | `declined` | `lapsed` |", || {
                let p = open_2491();
                let (aw, _) = payment::initiate_attempt(
                    Some(&p),
                    "CUST-1",
                    "pm-1",
                    ts("2026-03-03T19:59:59Z"),
                    60,
                )
                .map_err(|e| format!("{e:?}"))?;
                let dec = payment::settle_attempt_reply(
                    &aw,
                    &ProviderReply::Declined("declined".to_owned()),
                    ts("2026-03-03T20:00:00Z"),
                    10,
                );
                ensure!(
                    dec.payment.stage == PaymentStage::Lapsed
                        && dec
                            .events
                            .iter()
                            .any(|e| matches!(e, BillingEvent::PaymentLapsed { .. })),
                    "awaiting reply -> declined at cut-off -> Lapsed"
                );
                Ok(())
            });
            r.row(4, "| `open`, one attempt in `awaiting reply` (pending cancellation) | Handled exclusively by [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation) | `closed` or `voided` ([BR-BIL-006](br-bil-006-payment-of-a-cancelled-order.md)) |", || {
                let p = open_2491();
                let (aw, _) = payment::initiate_attempt(
                    Some(&p),
                    "CUST-1",
                    "pm-1",
                    ts("2026-03-03T19:59:00Z"),
                    60,
                )
                .map_err(|e| format!("{e:?}"))?;
                let pending_can =
                    payment::handle_order_cancelled(&aw, ts("2026-03-03T19:59:30Z")).payment;
                let no_lapse = payment::lapse(&pending_can, ts("2026-03-03T20:00:00Z"));
                ensure!(
                    matches!(
                        no_lapse.payment.stage,
                        PaymentStage::AwaitingReply {
                            cancellation_pending: true,
                            ..
                        }
                    ),
                    "lapse must leave pending-cancellation attempt to BIL-R002"
                );
                let dec_decl = payment::settle_attempt_reply(
                    &pending_can,
                    &ProviderReply::Declined("no funds".to_owned()),
                    ts("2026-03-03T20:00:01Z"),
                    10,
                );
                ensure!(
                    dec_decl.payment.stage == PaymentStage::Closed && dec_decl.events.is_empty(),
                    "pending cancellation -> declined must close silently"
                );
                let dec_acc = payment::settle_attempt_reply(
                    &pending_can,
                    &ProviderReply::Accepted,
                    ts("2026-03-03T20:00:01Z"),
                    10,
                );
                let dec_void = payment::settle_void_reply(
                    &dec_acc.payment,
                    &ProviderReply::Accepted,
                    ts("2026-03-03T20:00:02Z"),
                );
                ensure!(
                    matches!(dec_void.payment.stage, PaymentStage::Voided { .. }),
                    "pending cancellation -> authorized must void"
                );
                Ok(())
            });
            r.row(5, "| `authorized` | — | `authorized` |", || {
                let auth = authorized_2491();
                let dec = payment::lapse(&auth, ts("2026-03-03T20:00:00Z"));
                ensure!(
                    dec.payment.stage == PaymentStage::Authorized && dec.events.is_empty(),
                    "already authorized at cut-off stays Authorized"
                );
                Ok(())
            });
        }),
        // BR-BIL-004: 3 rows
        rule("BR-BIL-004", |r| {
            r.row(1, "| `24.91` | `23.79` | `23.79` | `1.12` |", || {
                let auth = authorized_2491();
                let d1 = payment::start_capture(&auth, 2379, ts("2026-03-04T07:40:00Z"));
                let d2 = payment::settle_capture_reply(
                    &d1.payment,
                    &ProviderReply::Accepted,
                    ts("2026-03-04T07:40:01Z"),
                );
                ensure!(
                    matches!(
                        d2.events.as_slice(),
                        [BillingEvent::PaymentCaptured {
                            captured_amount_cents: 2379,
                            released_amount_cents: 112,
                            ..
                        }]
                    ),
                    "2491 - 2379 must capture 2379 and release 112"
                );
                Ok(())
            });
            r.row(2, "| `24.91` | `24.91` | `24.91` | `0.00` |", || {
                let auth = authorized_2491();
                let d1 = payment::start_capture(&auth, 2491, ts("2026-03-04T07:40:00Z"));
                let d2 = payment::settle_capture_reply(
                    &d1.payment,
                    &ProviderReply::Accepted,
                    ts("2026-03-04T07:40:01Z"),
                );
                ensure!(
                    matches!(
                        d2.events.as_slice(),
                        [BillingEvent::PaymentCaptured {
                            captured_amount_cents: 2491,
                            released_amount_cents: 0,
                            ..
                        }]
                    ),
                    "2491 - 2491 must capture 2491 and release 0"
                );
                Ok(())
            });
            r.row(3, "| `40.00` | `0.00` | `0.00` | `40.00` |", || {
                let p40 = payment::open_payment(
                    "O-40".to_owned(),
                    "CUST-1".to_owned(),
                    4000,
                    ts("2026-03-03T20:00:00Z"),
                );
                let (aw, _) = payment::initiate_attempt(
                    Some(&p40),
                    "CUST-1",
                    "pm-1",
                    ts("2026-03-02T10:16:00Z"),
                    60,
                )
                .map_err(|e| format!("{e:?}"))?;
                let auth40 = payment::settle_attempt_reply(
                    &aw,
                    &ProviderReply::Accepted,
                    ts("2026-03-02T10:16:01Z"),
                    10,
                )
                .payment;
                let d1 = payment::start_capture(&auth40, 0, ts("2026-03-04T07:40:00Z"));
                ensure!(
                    matches!(
                        d1.instructions.as_slice(),
                        [ProviderInstruction::Void { .. }]
                    ),
                    "0 final total must issue Void instruction"
                );
                let d2 = payment::settle_capture_reply(
                    &d1.payment,
                    &ProviderReply::Accepted,
                    ts("2026-03-04T07:40:01Z"),
                );
                ensure!(
                    matches!(
                        d2.events.as_slice(),
                        [BillingEvent::PaymentCaptured {
                            captured_amount_cents: 0,
                            released_amount_cents: 4000,
                            ..
                        }]
                    ),
                    "4000 auth with 0 final total must capture 0 and release 4000"
                );
                Ok(())
            });
        }),
        // BR-BIL-005: 2 rows
        rule("BR-BIL-005", |r| {
            r.row(1, "| `24.91` | `24.91` | allowed |", || {
                let auth = authorized_2491();
                let dec = payment::start_capture(&auth, 2491, ts("2026-03-04T07:40:00Z"));
                ensure!(
                    matches!(
                        dec.instructions.as_slice(),
                        [ProviderInstruction::Capture {
                            amount_cents: 2491,
                            ..
                        }]
                    ) && dec.escalations.is_empty(),
                    "capture == 2491 must be allowed"
                );
                Ok(())
            });
            r.row(
                2,
                "| `24.91` | `24.92` | refused (exceeds authorized ceiling) |",
                || {
                    let auth = authorized_2491();
                    let dec = payment::start_capture(&auth, 2492, ts("2026-03-04T07:40:00Z"));
                    ensure!(
                        dec.instructions.is_empty()
                            && dec
                                .escalations
                                .iter()
                                .any(|e| e.kind == EscalationKind::CaptureAboveAuthorization),
                        "capture 2492 > 2491 must be refused and escalated"
                    );
                    Ok(())
                },
            );
        }),
        // BR-BIL-006: 5 rows
        rule("BR-BIL-006", |r| {
            r.row(
                1,
                "| `open` (all attempts settled) | `closed` | — |",
                || {
                    let p = open_2491();
                    let dec = payment::handle_order_cancelled(&p, ts("2026-03-03T19:00:00Z"));
                    ensure!(
                        dec.payment.stage == PaymentStage::Closed && dec.events.is_empty(),
                        "open cancelled -> Closed with no events"
                    );
                    Ok(())
                },
            );
            r.row(2, "| `open` (attempt `awaiting reply` → `declined`, even at or after cut-off) | `closed` | — |", || {
                let p = open_2491();
                let (aw, _) = payment::initiate_attempt(
                    Some(&p),
                    "CUST-1",
                    "pm-1",
                    ts("2026-03-03T19:59:00Z"),
                    60,
                )
                .map_err(|e| format!("{e:?}"))?;
                let can = payment::handle_order_cancelled(&aw, ts("2026-03-03T19:59:30Z")).payment;
                let dec = payment::settle_attempt_reply(
                    &can,
                    &ProviderReply::Declined("declined".to_owned()),
                    ts("2026-03-03T20:00:05Z"),
                    10,
                );
                ensure!(
                    dec.payment.stage == PaymentStage::Closed && dec.events.is_empty(),
                    "awaiting reply cancelled -> declined -> Closed silently even after cut-off"
                );
                Ok(())
            });
            r.row(3, "| `open` (attempt `awaiting reply` → `authorized`) | `authorized` → `voided` | `Payment Authorized`, `Payment Voided` |", || {
                let p = open_2491();
                let (aw, _) = payment::initiate_attempt(
                    Some(&p),
                    "CUST-1",
                    "pm-1",
                    ts("2026-03-03T19:59:00Z"),
                    60,
                )
                .map_err(|e| format!("{e:?}"))?;
                let can =
                    payment::handle_order_cancelled(&aw, ts("2026-03-03T19:59:30Z")).payment;
                let d_acc = payment::settle_attempt_reply(
                    &can,
                    &ProviderReply::Accepted,
                    ts("2026-03-03T19:59:35Z"),
                    10,
                );
                ensure!(
                    d_acc
                        .events
                        .iter()
                        .any(|e| matches!(e, BillingEvent::PaymentAuthorized { .. }))
                        && matches!(
                            d_acc.instructions.as_slice(),
                            [ProviderInstruction::Void { .. }]
                        ),
                    "awaiting reply cancelled -> accepted must announce PaymentAuthorized and issue Void"
                );
                let d_void = payment::settle_void_reply(
                    &d_acc.payment,
                    &ProviderReply::Accepted,
                    ts("2026-03-03T19:59:36Z"),
                );
                ensure!(
                    matches!(d_void.payment.stage, PaymentStage::Voided { .. })
                        && d_void
                            .events
                            .iter()
                            .any(|e| matches!(e, BillingEvent::PaymentVoided { .. })),
                    "void settlement must announce PaymentVoided"
                );
                Ok(())
            });
            r.row(4, "| `authorized` | `voided` | `Payment Voided` |", || {
                let auth = authorized_2491();
                let d1 = payment::handle_order_cancelled(&auth, ts("2026-03-03T19:00:00Z"));
                let d2 = payment::settle_void_reply(
                    &d1.payment,
                    &ProviderReply::Accepted,
                    ts("2026-03-03T19:00:01Z"),
                );
                ensure!(
                    matches!(d2.payment.stage, PaymentStage::Voided { .. })
                        && matches!(d2.events.as_slice(), [BillingEvent::PaymentVoided { .. }]),
                    "authorized cancelled -> Voided + PaymentVoided"
                );
                Ok(())
            });
            r.row(
                5,
                "| `lapsed`, `closed`, `voided` | Existing stage preserved | — |",
                || {
                    let lapsed = payment::lapse(&open_2491(), ts("2026-03-03T20:00:00Z")).payment;
                    let closed =
                        payment::handle_order_cancelled(&open_2491(), ts("2026-03-03T19:00:00Z"))
                            .payment;
                    let voiding = payment::handle_order_cancelled(
                        &authorized_2491(),
                        ts("2026-03-03T19:00:00Z"),
                    );
                    let voided = payment::settle_void_reply(
                        &voiding.payment,
                        &ProviderReply::Accepted,
                        ts("2026-03-03T19:00:01Z"),
                    )
                    .payment;
                    for term in [lapsed, closed, voided] {
                        let dec =
                            payment::handle_order_cancelled(&term, ts("2026-03-03T21:00:00Z"));
                        ensure!(
                            dec.payment.stage == term.stage && dec.events.is_empty(),
                            "terminal stage must be preserved on OrderCancelled"
                        );
                    }
                    Ok(())
                },
            );
        }),
        // BR-BIL-007: 4 rows
        rule("BR-BIL-007", |r| {
            r.row(1, "| `1.09` (line 1 refund) | `1.09` | allowed |", || {
                let cap = captured_2379();
                let d1 =
                    payment::handle_refund_granted(&cap, "REF-1", 109, ts("2026-03-05T09:00:00Z"));
                ensure!(
                    d1.instructions.len() == 1 && d1.escalations.is_empty(),
                    "first refund 109 <= 2379 allowed"
                );
                Ok(())
            });
            r.row(
                2,
                "| `17.80` (line 3 refund after `1.09`) | `18.89` | allowed |",
                || {
                    let cap = captured_2379();
                    let d1 = payment::handle_refund_granted(
                        &cap,
                        "REF-1",
                        109,
                        ts("2026-03-05T09:00:00Z"),
                    );
                    let p1 = payment::settle_refund_reply(
                        &d1.payment,
                        "REF-1",
                        &ProviderReply::Accepted,
                        ts("2026-03-05T09:00:01Z"),
                    )
                    .payment;
                    let d2 = payment::handle_refund_granted(
                        &p1,
                        "REF-2",
                        1780,
                        ts("2026-03-05T09:05:00Z"),
                    );
                    ensure!(
                        d2.instructions.len() == 1 && d2.escalations.is_empty(),
                        "cumulative 1889 <= 2379 allowed"
                    );
                    Ok(())
                },
            );
            r.row(3, "| `23.79` (single failed-delivery refund from `0.00` refunded) | `23.79` | allowed (exact captured ceiling) |", || {
                let cap = captured_2379();
                let d1 = payment::handle_refund_granted(
                    &cap,
                    "REF-DEL",
                    2379,
                    ts("2026-03-04T11:20:00Z"),
                );
                ensure!(
                    d1.instructions.len() == 1 && d1.escalations.is_empty(),
                    "exact captured ceiling 2379 allowed"
                );
                Ok(())
            });
            r.row(4, "| `17.80` (duplicate-amount excess after `18.89` refunded) | `36.69` | refused (exceeds `23.79` captured ceiling) |", || {
                let cap = captured_2379();
                let d1 =
                    payment::handle_refund_granted(&cap, "REF-1", 109, ts("2026-03-05T09:00:00Z"));
                let p1 = payment::settle_refund_reply(
                    &d1.payment,
                    "REF-1",
                    &ProviderReply::Accepted,
                    ts("2026-03-05T09:00:01Z"),
                )
                .payment;
                let d2 =
                    payment::handle_refund_granted(&p1, "REF-2", 1780, ts("2026-03-05T09:05:00Z"));
                let p2 = payment::settle_refund_reply(
                    &d2.payment,
                    "REF-2",
                    &ProviderReply::Accepted,
                    ts("2026-03-05T09:05:01Z"),
                )
                .payment;
                let d3 =
                    payment::handle_refund_granted(&p2, "REF-3", 1780, ts("2026-03-05T09:10:00Z"));
                ensure!(
                    d3.instructions.is_empty()
                        && d3
                            .escalations
                            .iter()
                            .any(|e| e.kind == EscalationKind::RefundAboveCapture),
                    "cumulative 3669 > 2379 must be refused and escalated"
                );
                Ok(())
            });
        }),
        // BR-BIL-008: 4 rows
        rule("BR-BIL-008", |r| {
            r.row(1, "| Authorize attempt `ATT-1` | Reply times out | Query status of `ATT-1`; issue a second attempt only after `ATT-1` settles as `declined` |", || {
                let p = open_2491();
                let (aw, _) = payment::initiate_attempt(
                    Some(&p),
                    "CUST-1",
                    "pm-1",
                    ts("2026-03-02T10:16:00Z"),
                    60,
                )
                .map_err(|e| format!("{e:?}"))?;
                let still_aw = payment::settle_attempt_reply(
                    &aw,
                    &ProviderReply::Unavailable("timeout".to_owned()),
                    ts("2026-03-02T10:16:05Z"),
                    10,
                )
                .payment;
                ensure!(
                    payment::initiate_attempt(
                        Some(&still_aw),
                        "CUST-1",
                        "pm-2",
                        ts("2026-03-02T10:16:10Z"),
                        60,
                    ) == Err(AttemptRefusal::EarlierAttemptAwaitingReply),
                    "timed-out ATT-1 must block second attempt until settled"
                );
                let settled_decl = payment::settle_attempt_reply(
                    &still_aw,
                    &ProviderReply::Declined("declined".to_owned()),
                    ts("2026-03-02T10:16:15Z"),
                    10,
                )
                .payment;
                ensure!(
                    payment::initiate_attempt(
                        Some(&settled_decl),
                        "CUST-1",
                        "pm-2",
                        ts("2026-03-02T10:16:20Z"),
                        60,
                    )
                    .is_ok(),
                    "second attempt allowed once ATT-1 settles declined"
                );
                Ok(())
            });
            r.row(2, "| Capture `CAP-O-1001` | Reply times out | Query status of `CAP-O-1001` until settled; record single capture |", || {
                let auth = authorized_2491();
                let d1 = payment::start_capture(&auth, 2379, ts("2026-03-04T07:40:00Z"));
                ensure!(
                    d1.instructions[0].id() == "CAP-O-1001",
                    "permanent ID CAP-O-1001"
                );
                let pending = payment::settle_capture_reply(
                    &d1.payment,
                    &ProviderReply::Unavailable("timeout".to_owned()),
                    ts("2026-03-04T07:40:05Z"),
                )
                .payment;
                ensure!(pending.is_unsettled(), "capture timeout remains unsettled");
                let settled = payment::settle_capture_reply(
                    &pending,
                    &ProviderReply::Accepted,
                    ts("2026-03-04T07:40:10Z"),
                );
                ensure!(
                    matches!(
                        settled.events.as_slice(),
                        [BillingEvent::PaymentCaptured { .. }]
                    ) && !settled.payment.is_unsettled(),
                    "reconciling CAP-O-1001 produces single capture"
                );
                Ok(())
            });
            r.row(3, "| Void `VOID-O-1001` | Reply times out | Query status of `VOID-O-1001` until settled; record single void |", || {
                let auth = authorized_2491();
                let d1 = payment::handle_order_cancelled(&auth, ts("2026-03-03T19:00:00Z"));
                ensure!(
                    d1.instructions[0].id() == "VOID-O-1001",
                    "permanent ID VOID-O-1001"
                );
                let pending = payment::settle_void_reply(
                    &d1.payment,
                    &ProviderReply::Unavailable("timeout".to_owned()),
                    ts("2026-03-03T19:00:05Z"),
                )
                .payment;
                ensure!(pending.is_unsettled(), "void timeout remains unsettled");
                let settled = payment::settle_void_reply(
                    &pending,
                    &ProviderReply::Accepted,
                    ts("2026-03-03T19:00:10Z"),
                );
                ensure!(
                    matches!(
                        settled.events.as_slice(),
                        [BillingEvent::PaymentVoided { .. }]
                    ) && !settled.payment.is_unsettled(),
                    "reconciling VOID-O-1001 produces single void"
                );
                Ok(())
            });
            r.row(4, "| Refund `REF-1` | Duplicate `Refund Granted(REF-1)` or timeout | Query status of `REF-1` or observe paid `REF-1`; execute single payout |", || {
                let cap = captured_2379();
                let d1 =
                    payment::handle_refund_granted(&cap, "REF-1", 109, ts("2026-03-05T09:00:00Z"));
                ensure!(d1.instructions[0].id() == "REF-1", "permanent ID REF-1");
                let dup_pending = payment::handle_refund_granted(
                    &d1.payment,
                    "REF-1",
                    109,
                    ts("2026-03-05T09:00:02Z"),
                );
                ensure!(
                    dup_pending.instructions.is_empty(),
                    "duplicate RefundGranted while pending must be no-op"
                );
                let paid = payment::settle_refund_reply(
                    &d1.payment,
                    "REF-1",
                    &ProviderReply::Accepted,
                    ts("2026-03-05T09:00:05Z"),
                );
                let dup_paid = payment::handle_refund_granted(
                    &paid.payment,
                    "REF-1",
                    109,
                    ts("2026-03-05T09:00:10Z"),
                );
                ensure!(
                    dup_paid.instructions.is_empty() && dup_paid.events.is_empty(),
                    "duplicate RefundGranted after paid must be no-op"
                );
                Ok(())
            });
        }),
    ]
}

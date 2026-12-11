//! Exhaustive domain rule and invariant unit tests covering every KB `# Examples` row (BR-BIL-001..BR-BIL-008).
//! @implements BR-BIL-001, BR-BIL-002, BR-BIL-003, BR-BIL-004, BR-BIL-005, BR-BIL-006, BR-BIL-007, BR-BIL-008, BR-GEN-002, BIL-R001, BIL-R002, BIL-R003, BIL-R004, ADR-0007

use billing_domain::payment::{
    self, AttemptOutcome, AttemptRefusal, BillingEvent, BillingRefund, EscalationKind, HeldRefund,
    Payment, PaymentStage, ProviderInstruction, ProviderReply, RefundState,
};
use chrono::{DateTime, Utc};

fn ts(s: &str) -> DateTime<Utc> {
    clock::parse_rfc3339_utc(s).unwrap()
}

fn open_2491() -> Payment {
    payment::open_payment(
        "O-1001".to_owned(),
        "CUST-1".to_owned(),
        2491,
        ts("2026-03-03T20:00:00Z"),
    )
}

fn authorized_2491() -> Payment {
    let p = open_2491();
    let (p1, _) =
        payment::initiate_attempt(Some(&p), "CUST-1", "pm-2", ts("2026-03-02T10:17:00Z"), 180)
            .unwrap();
    payment::settle_attempt_reply(
        &p1,
        &ProviderReply::Accepted,
        ts("2026-03-02T10:17:01Z"),
        15,
    )
    .payment
}

fn captured_2379() -> Payment {
    let p = authorized_2491();
    let dec1 = payment::start_capture(&p, 2379, ts("2026-03-04T07:40:01Z"));
    payment::settle_capture_reply(
        &dec1.payment,
        &ProviderReply::Accepted,
        ts("2026-03-04T07:40:02Z"),
    )
    .payment
}

// --- BR-BIL-001 (2 rows) ---

#[test]
fn br_bil_001_row_1_authorize_exact_maximum_total_allowed() {
    let p = open_2491();
    let (_, instr) =
        payment::initiate_attempt(Some(&p), "CUST-1", "pm-1", ts("2026-03-02T10:17:00Z"), 180)
            .unwrap();
    assert!(matches!(
        instr,
        ProviderInstruction::Authorize {
            amount_cents: 2491,
            ..
        }
    ));
}

#[test]
fn br_bil_001_row_2_authorize_non_maximum_amount_refused() {
    // Domain initiates strictly for payment.maximum_total_cents (2491, never estimated 2471),
    // and any ProviderReply::Conflict leaves the payment stage untouched (reconciled via escalation).
    let p = open_2491();
    let (p1, instr) =
        payment::initiate_attempt(Some(&p), "CUST-1", "pm-1", ts("2026-03-02T10:17:00Z"), 180)
            .unwrap();
    match instr {
        ProviderInstruction::Authorize { amount_cents, .. } => {
            assert_eq!(amount_cents, 2491);
            assert_ne!(amount_cents, 2471);
        }
        other => panic!("expected Authorize instruction, got {other:?}"),
    }
    let dec = payment::settle_attempt_reply(
        &p1,
        &ProviderReply::Conflict("amount mismatch".to_owned()),
        ts("2026-03-02T10:17:01Z"),
        15,
    );
    assert_eq!(dec.payment.stage, p1.stage);
    assert!(dec.events.is_empty());
}

// --- BR-BIL-002 (4 rows) ---

#[test]
fn br_bil_002_row_1_open_all_declined_before_cutoff_allowed() {
    let p0 = open_2491();
    let (p1, _) =
        payment::initiate_attempt(Some(&p0), "CUST-1", "pm-1", ts("2026-03-03T19:50:00Z"), 180)
            .unwrap();
    let p2 = payment::settle_attempt_reply(
        &p1,
        &ProviderReply::Declined("insufficient funds".to_owned()),
        ts("2026-03-03T19:51:00Z"),
        15,
    )
    .payment;
    assert_eq!(p2.stage, PaymentStage::Open);

    let (p3, instr) =
        payment::initiate_attempt(Some(&p2), "CUST-1", "pm-2", ts("2026-03-03T19:59:00Z"), 180)
            .unwrap();
    assert!(matches!(
        instr,
        ProviderInstruction::Authorize { ref id, .. } if id == "ATT-O-1001-2"
    ));
    assert_eq!(p3.stage.as_str(), "awaiting-reply");
}

#[test]
fn br_bil_002_row_2_attempt_awaiting_reply_refused() {
    let p0 = open_2491();
    let (p1, _) =
        payment::initiate_attempt(Some(&p0), "CUST-1", "pm-1", ts("2026-03-03T19:58:00Z"), 180)
            .unwrap();
    assert_eq!(
        payment::initiate_attempt(Some(&p1), "CUST-1", "pm-2", ts("2026-03-03T19:59:00Z"), 180),
        Err(AttemptRefusal::EarlierAttemptAwaitingReply)
    );
}

#[test]
fn br_bil_002_row_3_at_exact_cutoff_refused() {
    let p0 = open_2491();
    let (p1, _) =
        payment::initiate_attempt(Some(&p0), "CUST-1", "pm-1", ts("2026-03-03T19:50:00Z"), 180)
            .unwrap();
    let p2 = payment::settle_attempt_reply(
        &p1,
        &ProviderReply::Declined("declined".to_owned()),
        ts("2026-03-03T19:51:00Z"),
        15,
    )
    .payment;
    assert_eq!(
        payment::initiate_attempt(Some(&p2), "CUST-1", "pm-2", ts("2026-03-03T20:00:00Z"), 180),
        Err(AttemptRefusal::OrderCutOffReached(ts(
            "2026-03-03T20:00:00Z"
        )))
    );
}

#[test]
fn br_bil_002_row_4_already_authorized_refused() {
    let p = authorized_2491();
    assert_eq!(
        payment::initiate_attempt(Some(&p), "CUST-1", "pm-3", ts("2026-03-03T19:59:00Z"), 180),
        Err(AttemptRefusal::PaymentClosedToAttempts("authorized"))
    );
}

// --- BR-BIL-003 (5 rows) ---

#[test]
fn br_bil_003_row_1_open_settled_at_cutoff_lapses() {
    let dec = payment::lapse(&open_2491(), ts("2026-03-03T20:00:00Z"));
    assert_eq!(dec.payment.stage, PaymentStage::Lapsed);
    assert_eq!(
        dec.events,
        vec![BillingEvent::PaymentLapsed {
            order_number: "O-1001".to_owned(),
            occurred_at: ts("2026-03-03T20:00:00Z"),
        }]
    );
}

#[test]
fn br_bil_003_row_2_awaiting_reply_at_cutoff_resolves_authorized() {
    let (p1, _) = payment::initiate_attempt(
        Some(&open_2491()),
        "CUST-1",
        "pm-1",
        ts("2026-03-03T19:59:30Z"),
        180,
    )
    .unwrap();
    let lapse_dec = payment::lapse(&p1, ts("2026-03-03T20:00:00Z"));
    assert_eq!(lapse_dec.payment.stage, p1.stage);

    let settle_dec = payment::settle_attempt_reply(
        &p1,
        &ProviderReply::Accepted,
        ts("2026-03-03T20:00:05Z"),
        15,
    );
    assert_eq!(settle_dec.payment.stage, PaymentStage::Authorized);
    assert_eq!(
        settle_dec.events,
        vec![BillingEvent::PaymentAuthorized {
            order_number: "O-1001".to_owned(),
            authorized_amount_cents: 2491,
            occurred_at: ts("2026-03-03T20:00:05Z"),
        }]
    );
}

#[test]
fn br_bil_003_row_3_awaiting_reply_at_cutoff_resolves_declined_then_lapsed() {
    let (p1, _) = payment::initiate_attempt(
        Some(&open_2491()),
        "CUST-1",
        "pm-1",
        ts("2026-03-03T19:59:30Z"),
        180,
    )
    .unwrap();
    let settle_dec = payment::settle_attempt_reply(
        &p1,
        &ProviderReply::Declined("insufficient funds".to_owned()),
        ts("2026-03-03T20:00:05Z"),
        15,
    );
    assert_eq!(settle_dec.payment.stage, PaymentStage::Lapsed);
    assert_eq!(settle_dec.events.len(), 2);
}

#[test]
fn br_bil_003_row_4_awaiting_reply_pending_cancellation_handled_by_bil_r002() {
    let (p1, _) = payment::initiate_attempt(
        Some(&open_2491()),
        "CUST-1",
        "pm-1",
        ts("2026-03-03T19:59:30Z"),
        180,
    )
    .unwrap();
    let p_can = payment::handle_order_cancelled(&p1, ts("2026-03-03T19:59:45Z")).payment;
    assert_eq!(
        p_can.stage,
        PaymentStage::AwaitingReply {
            attempt_id: "ATT-O-1001-1".to_owned(),
            cancellation_pending: true,
        }
    );

    let d_dec = payment::settle_attempt_reply(
        &p_can,
        &ProviderReply::Declined("card".to_owned()),
        ts("2026-03-03T20:00:05Z"),
        15,
    );
    assert_eq!(d_dec.payment.stage, PaymentStage::Closed);
    assert!(d_dec.events.is_empty());

    let a_dec = payment::settle_attempt_reply(
        &p_can,
        &ProviderReply::Accepted,
        ts("2026-03-03T20:00:05Z"),
        15,
    );
    assert_eq!(
        a_dec.instructions,
        vec![ProviderInstruction::Void {
            id: "VOID-O-1001".to_owned(),
            order_number: "O-1001".to_owned(),
        }]
    );
    let v_dec = payment::settle_void_reply(
        &a_dec.payment,
        &ProviderReply::Accepted,
        ts("2026-03-03T20:00:06Z"),
    );
    assert_eq!(
        v_dec.payment.stage,
        PaymentStage::Voided {
            released_cents: 2491
        }
    );
}

#[test]
fn br_bil_003_row_5_authorized_at_cutoff_remains_authorized() {
    let dec = payment::lapse(&authorized_2491(), ts("2026-03-03T20:00:00Z"));
    assert_eq!(dec.payment.stage, PaymentStage::Authorized);
    assert!(dec.events.is_empty());
}

// --- BR-BIL-004 (3 rows) ---

#[test]
fn br_bil_004_row_1_capture_2379_releases_112() {
    let dec1 = payment::start_capture(&authorized_2491(), 2379, ts("2026-03-04T07:40:01Z"));
    assert_eq!(
        dec1.instructions,
        vec![ProviderInstruction::Capture {
            id: "CAP-O-1001".to_owned(),
            order_number: "O-1001".to_owned(),
            amount_cents: 2379,
        }]
    );
    let dec2 = payment::settle_capture_reply(
        &dec1.payment,
        &ProviderReply::Accepted,
        ts("2026-03-04T07:40:02Z"),
    );
    assert_eq!(
        dec2.payment.stage,
        PaymentStage::Captured {
            captured_cents: 2379,
            released_cents: 112,
            refunds: Vec::new(),
        }
    );
    assert_eq!(
        dec2.events,
        vec![BillingEvent::PaymentCaptured {
            order_number: "O-1001".to_owned(),
            captured_amount_cents: 2379,
            released_amount_cents: 112,
            occurred_at: ts("2026-03-04T07:40:02Z"),
        }]
    );
}

#[test]
fn br_bil_004_row_2_capture_exact_2491_releases_0() {
    let dec1 = payment::start_capture(&authorized_2491(), 2491, ts("2026-03-04T07:40:01Z"));
    let dec2 = payment::settle_capture_reply(
        &dec1.payment,
        &ProviderReply::Accepted,
        ts("2026-03-04T07:40:02Z"),
    );
    assert_eq!(
        dec2.payment.stage,
        PaymentStage::Captured {
            captured_cents: 2491,
            released_cents: 0,
            refunds: Vec::new(),
        }
    );
    assert_eq!(
        dec2.events,
        vec![BillingEvent::PaymentCaptured {
            order_number: "O-1001".to_owned(),
            captured_amount_cents: 2491,
            released_amount_cents: 0,
            occurred_at: ts("2026-03-04T07:40:02Z"),
        }]
    );
}

#[test]
fn br_bil_004_row_3_capture_0_uses_void_and_releases_4000() {
    let p0 = payment::open_payment(
        "O-1009".to_owned(),
        "CUST-1".to_owned(),
        4000,
        ts("2026-03-03T20:00:00Z"),
    );
    let (p1, _) =
        payment::initiate_attempt(Some(&p0), "CUST-1", "pm-1", ts("2026-03-02T10:17:00Z"), 180)
            .unwrap();
    let p_auth = payment::settle_attempt_reply(
        &p1,
        &ProviderReply::Accepted,
        ts("2026-03-02T10:17:01Z"),
        15,
    )
    .payment;
    let dec1 = payment::start_capture(&p_auth, 0, ts("2026-03-04T07:40:01Z"));
    assert_eq!(
        dec1.instructions,
        vec![ProviderInstruction::Void {
            id: "VOID-O-1009".to_owned(),
            order_number: "O-1009".to_owned(),
        }]
    );
    let dec2 = payment::settle_capture_reply(
        &dec1.payment,
        &ProviderReply::Accepted,
        ts("2026-03-04T07:40:02Z"),
    );
    assert_eq!(
        dec2.payment.stage,
        PaymentStage::Captured {
            captured_cents: 0,
            released_cents: 4000,
            refunds: Vec::new(),
        }
    );
    assert_eq!(
        dec2.events,
        vec![BillingEvent::PaymentCaptured {
            order_number: "O-1009".to_owned(),
            captured_amount_cents: 0,
            released_amount_cents: 4000,
            occurred_at: ts("2026-03-04T07:40:02Z"),
        }]
    );
}

// --- BR-BIL-005 (2 rows) ---

#[test]
fn br_bil_005_row_1_capture_equal_to_authorized_allowed() {
    let dec = payment::start_capture(&authorized_2491(), 2491, ts("2026-03-04T07:40:01Z"));
    assert!(dec.escalations.is_empty());
    assert_eq!(
        dec.payment.stage,
        PaymentStage::Capturing {
            final_total_cents: 2491,
            instruction_id: "CAP-O-1001".to_owned(),
            held_refunds: Vec::new(),
        }
    );
}

#[test]
fn br_bil_005_row_2_capture_above_authorized_refused_and_escalated() {
    let dec = payment::start_capture(&authorized_2491(), 2492, ts("2026-03-04T07:40:01Z"));
    assert_eq!(dec.payment.stage, PaymentStage::Authorized);
    assert!(dec.instructions.is_empty());
    assert_eq!(dec.escalations.len(), 1);
    assert_eq!(
        dec.escalations[0].kind,
        EscalationKind::CaptureAboveAuthorization
    );
}

// --- BR-BIL-006 (5 rows) ---

#[test]
fn br_bil_006_row_1_open_cancelled_becomes_closed() {
    let dec = payment::handle_order_cancelled(&open_2491(), ts("2026-03-03T18:00:00Z"));
    assert_eq!(dec.payment.stage, PaymentStage::Closed);
    assert!(dec.events.is_empty());
}

#[test]
fn br_bil_006_row_2_awaiting_reply_cancelled_then_declined_closes_silently() {
    let (p1, _) = payment::initiate_attempt(
        Some(&open_2491()),
        "CUST-1",
        "pm-1",
        ts("2026-03-03T19:59:00Z"),
        180,
    )
    .unwrap();
    let p_can = payment::handle_order_cancelled(&p1, ts("2026-03-03T19:59:10Z")).payment;
    let dec = payment::settle_attempt_reply(
        &p_can,
        &ProviderReply::Declined("declined".to_owned()),
        ts("2026-03-03T20:00:10Z"),
        15,
    );
    assert_eq!(dec.payment.stage, PaymentStage::Closed);
    assert!(dec.events.is_empty());
    assert_eq!(dec.payment.attempts.len(), 1);
    assert!(matches!(
        dec.payment.attempts[0].outcome,
        AttemptOutcome::Declined { ref reason, .. } if reason == "declined"
    ));
}

#[test]
fn br_bil_006_row_3_awaiting_reply_cancelled_then_authorized_voids() {
    let (p1, _) = payment::initiate_attempt(
        Some(&open_2491()),
        "CUST-1",
        "pm-1",
        ts("2026-03-03T19:59:00Z"),
        180,
    )
    .unwrap();
    let p_can = payment::handle_order_cancelled(&p1, ts("2026-03-03T19:59:10Z")).payment;
    let d_auth = payment::settle_attempt_reply(
        &p_can,
        &ProviderReply::Accepted,
        ts("2026-03-03T19:59:20Z"),
        15,
    );
    assert_eq!(
        d_auth.events,
        vec![BillingEvent::PaymentAuthorized {
            order_number: "O-1001".to_owned(),
            authorized_amount_cents: 2491,
            occurred_at: ts("2026-03-03T19:59:20Z"),
        }]
    );
    assert_eq!(
        d_auth.instructions,
        vec![ProviderInstruction::Void {
            id: "VOID-O-1001".to_owned(),
            order_number: "O-1001".to_owned(),
        }]
    );
    let d_void = payment::settle_void_reply(
        &d_auth.payment,
        &ProviderReply::Accepted,
        ts("2026-03-03T19:59:21Z"),
    );
    assert_eq!(
        d_void.payment.stage,
        PaymentStage::Voided {
            released_cents: 2491
        }
    );
    assert_eq!(
        d_void.events,
        vec![BillingEvent::PaymentVoided {
            order_number: "O-1001".to_owned(),
            released_amount_cents: 2491,
            occurred_at: ts("2026-03-03T19:59:21Z"),
        }]
    );
}

#[test]
fn br_bil_006_row_4_authorized_cancelled_voids() {
    let d1 = payment::handle_order_cancelled(&authorized_2491(), ts("2026-03-03T19:00:00Z"));
    assert_eq!(
        d1.instructions,
        vec![ProviderInstruction::Void {
            id: "VOID-O-1001".to_owned(),
            order_number: "O-1001".to_owned(),
        }]
    );
    let d2 = payment::settle_void_reply(
        &d1.payment,
        &ProviderReply::Accepted,
        ts("2026-03-03T19:00:01Z"),
    );
    assert_eq!(
        d2.payment.stage,
        PaymentStage::Voided {
            released_cents: 2491
        }
    );
    assert_eq!(
        d2.events,
        vec![BillingEvent::PaymentVoided {
            order_number: "O-1001".to_owned(),
            released_amount_cents: 2491,
            occurred_at: ts("2026-03-03T19:00:01Z"),
        }]
    );
}

#[test]
fn br_bil_006_row_5_terminal_stages_preserved_on_cancel() {
    let lapsed = payment::lapse(&open_2491(), ts("2026-03-03T20:00:00Z")).payment;
    let closed = payment::handle_order_cancelled(&open_2491(), ts("2026-03-03T18:00:00Z")).payment;
    let voiding =
        payment::handle_order_cancelled(&authorized_2491(), ts("2026-03-03T19:00:00Z")).payment;
    let voided = payment::settle_void_reply(
        &voiding,
        &ProviderReply::Accepted,
        ts("2026-03-03T19:00:01Z"),
    )
    .payment;

    for p in [lapsed, closed, voided] {
        let dec = payment::handle_order_cancelled(&p, ts("2026-03-03T19:30:00Z"));
        assert_eq!(dec.payment.stage, p.stage);
        assert!(dec.events.is_empty());
        assert!(dec.instructions.is_empty());
    }
}

// --- BR-BIL-007 (4 rows) ---

#[test]
fn br_bil_007_row_1_first_line_refund_109_allowed() {
    let d1 =
        payment::handle_refund_granted(&captured_2379(), "REF-1", 109, ts("2026-03-05T09:00:00Z"));
    assert_eq!(
        d1.instructions,
        vec![ProviderInstruction::PayOut {
            id: "REF-1".to_owned(),
            order_number: "O-1001".to_owned(),
            refund_reference: "REF-1".to_owned(),
            amount_cents: 109,
        }]
    );
    let d2 = payment::settle_refund_reply(
        &d1.payment,
        "REF-1",
        &ProviderReply::Accepted,
        ts("2026-03-05T09:00:01Z"),
    );
    assert_eq!(
        d2.events,
        vec![BillingEvent::PaymentRefunded {
            order_number: "O-1001".to_owned(),
            refund_reference: "REF-1".to_owned(),
            amount_cents: 109,
            cumulative_refunded_cents: 109,
            occurred_at: ts("2026-03-05T09:00:01Z"),
        }]
    );
}

#[test]
fn br_bil_007_row_2_second_line_refund_1780_cumulative_1889_allowed() {
    let p1 =
        payment::handle_refund_granted(&captured_2379(), "REF-1", 109, ts("2026-03-05T09:00:00Z"))
            .payment;
    let p1 = payment::settle_refund_reply(
        &p1,
        "REF-1",
        &ProviderReply::Accepted,
        ts("2026-03-05T09:00:01Z"),
    )
    .payment;
    let d2 = payment::handle_refund_granted(&p1, "REF-2", 1780, ts("2026-03-05T09:05:00Z"));
    let d3 = payment::settle_refund_reply(
        &d2.payment,
        "REF-2",
        &ProviderReply::Accepted,
        ts("2026-03-05T09:05:01Z"),
    );
    assert_eq!(
        d3.events,
        vec![BillingEvent::PaymentRefunded {
            order_number: "O-1001".to_owned(),
            refund_reference: "REF-2".to_owned(),
            amount_cents: 1780,
            cumulative_refunded_cents: 1889,
            occurred_at: ts("2026-03-05T09:05:01Z"),
        }]
    );
}

#[test]
fn br_bil_007_row_3_full_delivery_refund_2379_exact_ceiling_allowed() {
    let d1 = payment::handle_refund_granted(
        &captured_2379(),
        "REF-DEL",
        2379,
        ts("2026-03-04T11:20:01Z"),
    );
    assert!(d1.escalations.is_empty());
    let d2 = payment::settle_refund_reply(
        &d1.payment,
        "REF-DEL",
        &ProviderReply::Accepted,
        ts("2026-03-04T11:20:02Z"),
    );
    assert_eq!(
        d2.events,
        vec![BillingEvent::PaymentRefunded {
            order_number: "O-1001".to_owned(),
            refund_reference: "REF-DEL".to_owned(),
            amount_cents: 2379,
            cumulative_refunded_cents: 2379,
            occurred_at: ts("2026-03-04T11:20:02Z"),
        }]
    );
}

#[test]
fn br_bil_007_row_4_refund_exceeding_captured_ceiling_refused() {
    let p1 =
        payment::handle_refund_granted(&captured_2379(), "REF-1", 109, ts("2026-03-05T09:00:00Z"))
            .payment;
    let p1 = payment::settle_refund_reply(
        &p1,
        "REF-1",
        &ProviderReply::Accepted,
        ts("2026-03-05T09:00:01Z"),
    )
    .payment;
    let p2 = payment::handle_refund_granted(&p1, "REF-2", 1780, ts("2026-03-05T09:05:00Z")).payment;
    let p2 = payment::settle_refund_reply(
        &p2,
        "REF-2",
        &ProviderReply::Accepted,
        ts("2026-03-05T09:05:01Z"),
    )
    .payment;

    let excess = payment::handle_refund_granted(&p2, "REF-3", 1780, ts("2026-03-05T09:06:00Z"));
    assert!(excess.instructions.is_empty());
    assert_eq!(excess.escalations.len(), 1);
    assert_eq!(
        excess.escalations[0].kind,
        EscalationKind::RefundAboveCapture
    );
}

// --- BR-BIL-008 (4 rows) ---

#[test]
fn br_bil_008_row_1_authorize_timeout_blocks_second_attempt_until_settled_declined() {
    let p0 = open_2491();
    let (p1, _) =
        payment::initiate_attempt(Some(&p0), "CUST-1", "pm-1", ts("2026-03-02T10:15:00Z"), 180)
            .unwrap();
    let p_unavail = payment::settle_attempt_reply(
        &p1,
        &ProviderReply::Unavailable("timeout".to_owned()),
        ts("2026-03-02T10:15:05Z"),
        15,
    )
    .payment;
    assert_eq!(
        payment::initiate_attempt(
            Some(&p_unavail),
            "CUST-1",
            "pm-2",
            ts("2026-03-02T10:15:10Z"),
            180
        ),
        Err(AttemptRefusal::EarlierAttemptAwaitingReply)
    );
    let p_open = payment::settle_attempt_reply(
        &p_unavail,
        &ProviderReply::Declined("declined".to_owned()),
        ts("2026-03-02T10:15:20Z"),
        15,
    )
    .payment;
    let (p2, _) = payment::initiate_attempt(
        Some(&p_open),
        "CUST-1",
        "pm-2",
        ts("2026-03-02T10:15:25Z"),
        180,
    )
    .unwrap();
    let auth = payment::settle_attempt_reply(
        &p2,
        &ProviderReply::Accepted,
        ts("2026-03-02T10:15:26Z"),
        15,
    );
    assert_eq!(auth.payment.stage, PaymentStage::Authorized);
    assert_eq!(
        auth.payment
            .summary_for_attempt("ATT-O-1001-2")
            .attempt_status,
        "authorized"
    );
}

#[test]
fn br_bil_008_row_2_capture_timeout_reconciled_to_single_capture() {
    let cap_start = payment::start_capture(&authorized_2491(), 2379, ts("2026-03-04T07:40:01Z"));
    let still_capturing = payment::settle_capture_reply(
        &cap_start.payment,
        &ProviderReply::Unavailable("timeout".to_owned()),
        ts("2026-03-04T07:40:05Z"),
    )
    .payment;
    assert!(still_capturing.is_unsettled());
    let settled = payment::settle_capture_reply(
        &still_capturing,
        &ProviderReply::Accepted,
        ts("2026-03-04T07:40:10Z"),
    );
    assert_eq!(
        settled.payment.stage,
        PaymentStage::Captured {
            captured_cents: 2379,
            released_cents: 112,
            refunds: Vec::new(),
        }
    );
    assert_eq!(settled.events.len(), 1);
}

#[test]
fn br_bil_008_row_3_void_timeout_reconciled_to_single_void() {
    let void_start =
        payment::handle_order_cancelled(&authorized_2491(), ts("2026-03-03T19:00:00Z"));
    let still_voiding = payment::settle_void_reply(
        &void_start.payment,
        &ProviderReply::Unavailable("timeout".to_owned()),
        ts("2026-03-03T19:00:05Z"),
    )
    .payment;
    assert!(still_voiding.is_unsettled());
    let settled = payment::settle_void_reply(
        &still_voiding,
        &ProviderReply::Accepted,
        ts("2026-03-03T19:00:10Z"),
    );
    assert_eq!(
        settled.payment.stage,
        PaymentStage::Voided {
            released_cents: 2491
        }
    );
    assert_eq!(settled.events.len(), 1);
}

#[test]
fn br_bil_008_row_4_duplicate_refund_granted_or_timeout_single_payout() {
    let cap = captured_2379();
    let d1 = payment::handle_refund_granted(&cap, "REF-1", 109, ts("2026-03-05T09:00:00Z"));
    assert_eq!(d1.instructions.len(), 1);
    let still_pending = payment::settle_refund_reply(
        &d1.payment,
        "REF-1",
        &ProviderReply::Unavailable("timeout".to_owned()),
        ts("2026-03-05T09:00:05Z"),
    )
    .payment;
    // Duplicate Refund Granted for same REF-1 must not issue a second payout
    let dup =
        payment::handle_refund_granted(&still_pending, "REF-1", 109, ts("2026-03-05T09:00:06Z"));
    assert!(dup.instructions.is_empty());
    let settled = payment::settle_refund_reply(
        &dup.payment,
        "REF-1",
        &ProviderReply::Accepted,
        ts("2026-03-05T09:00:10Z"),
    );
    assert_eq!(
        settled.payment.stage,
        PaymentStage::Captured {
            captured_cents: 2379,
            released_cents: 112,
            refunds: vec![BillingRefund {
                reference: "REF-1".to_owned(),
                amount_cents: 109,
                state: RefundState::Paid,
            }],
        }
    );
}

// --- payment_test parity (3 tests) ---

#[test]
fn attempt_window_valid_until_and_404_expiry() {
    let t0 = ts("2026-03-02T10:15:00Z");
    let cut_off = ts("2026-03-03T20:00:00Z");
    let p = payment::open_payment("O-1001".to_owned(), "CUST-1".to_owned(), 2491, cut_off);

    assert_eq!(
        payment::initiate_attempt(None, "CUST-1", "pm-1", t0, 60),
        Err(AttemptRefusal::PaymentPending)
    );
    assert_eq!(
        payment::initiate_attempt(Some(&p), "OTHER", "pm-1", t0, 60),
        Err(AttemptRefusal::PaymentPending)
    );
    assert_eq!(
        payment::initiate_attempt(Some(&p), "CUST-1", "   ", t0, 60),
        Err(AttemptRefusal::PaymentMethodBlank)
    );
    assert_eq!(
        payment::initiate_attempt(Some(&p), "CUST-1", "\u{00A0}", t0, 60),
        Err(AttemptRefusal::PaymentMethodBlank)
    );
    assert_eq!(
        payment::initiate_attempt(Some(&p), "CUST-1", "pm-1", cut_off, 60),
        Err(AttemptRefusal::OrderCutOffReached(cut_off))
    );

    let (awaiting, instr) = payment::initiate_attempt(Some(&p), "CUST-1", "pm-1", t0, 60).unwrap();
    let expected_valid_until = ts("2026-03-02T10:16:00Z");
    assert_eq!(
        instr,
        ProviderInstruction::Authorize {
            id: "ATT-O-1001-1".to_owned(),
            order_number: "O-1001".to_owned(),
            payment_method: "pm-1".to_owned(),
            amount_cents: 2491,
            valid_until: expected_valid_until,
        }
    );
    assert!(awaiting.is_unsettled());
    assert_eq!(
        payment::initiate_attempt(Some(&awaiting), "CUST-1", "pm-2", t0, 60),
        Err(AttemptRefusal::EarlierAttemptAwaitingReply)
    );

    let t_mid = ts("2026-03-02T10:16:05Z");
    let dec_mid = payment::settle_attempt_reply(&awaiting, &ProviderReply::NotFound, t_mid, 10);
    assert_eq!(
        dec_mid.payment.stage,
        PaymentStage::AwaitingReply {
            attempt_id: "ATT-O-1001-1".to_owned(),
            cancellation_pending: false,
        }
    );
    assert!(dec_mid.events.is_empty());

    let t_expired = ts("2026-03-02T10:16:10Z");
    let dec_exp = payment::settle_attempt_reply(&awaiting, &ProviderReply::NotFound, t_expired, 10);
    assert_eq!(dec_exp.payment.stage, PaymentStage::Open);
    assert_eq!(
        dec_exp.events,
        vec![BillingEvent::PaymentDeclined {
            order_number: "O-1001".to_owned(),
            decline_reason: "provider unavailable".to_owned(),
            occurred_at: t_expired,
        }]
    );

    let t_near_cutoff = ts("2026-03-03T19:59:30Z");
    let (near_awaiting, near_instr) =
        payment::initiate_attempt(Some(&p), "CUST-1", "pm-1", t_near_cutoff, 180).unwrap();
    assert_eq!(
        near_instr,
        ProviderInstruction::Authorize {
            id: "ATT-O-1001-1".to_owned(),
            order_number: "O-1001".to_owned(),
            payment_method: "pm-1".to_owned(),
            amount_cents: 2491,
            valid_until: cut_off,
        }
    );
    assert_eq!(near_awaiting.attempts[0].valid_until, cut_off);
}

#[test]
fn post_cutoff_authorized_counts_unless_cancellation_pending() {
    let t_before = ts("2026-03-03T19:59:30Z");
    let cut_off = ts("2026-03-03T20:00:00Z");
    let t_after = ts("2026-03-03T20:00:05Z");
    let p = payment::open_payment("O-1001".to_owned(), "CUST-1".to_owned(), 2491, cut_off);
    let (awaiting, _) =
        payment::initiate_attempt(Some(&p), "CUST-1", "pm-1", t_before, 60).unwrap();

    let dec_auth = payment::settle_attempt_reply(&awaiting, &ProviderReply::Accepted, t_after, 10);
    assert_eq!(dec_auth.payment.stage, PaymentStage::Authorized);
    assert_eq!(
        dec_auth.events,
        vec![BillingEvent::PaymentAuthorized {
            order_number: "O-1001".to_owned(),
            authorized_amount_cents: 2491,
            occurred_at: t_after,
        }]
    );
    assert!(dec_auth.instructions.is_empty());

    let pending_cancel = payment::handle_order_cancelled(&awaiting, t_after).payment;
    let dec_void =
        payment::settle_attempt_reply(&pending_cancel, &ProviderReply::Accepted, t_after, 10);
    assert_eq!(
        dec_void.payment.stage,
        PaymentStage::Voiding {
            instruction_id: "VOID-O-1001".to_owned(),
        }
    );
    assert_eq!(
        dec_void.events,
        vec![BillingEvent::PaymentAuthorized {
            order_number: "O-1001".to_owned(),
            authorized_amount_cents: 2491,
            occurred_at: t_after,
        }]
    );
    assert_eq!(
        dec_void.instructions,
        vec![ProviderInstruction::Void {
            id: "VOID-O-1001".to_owned(),
            order_number: "O-1001".to_owned(),
        }]
    );

    let dec_422 = payment::settle_attempt_reply(
        &awaiting,
        &ProviderReply::PermanentError {
            status: 422,
            reason: "bad payload".to_owned(),
        },
        t_before,
        10,
    );
    assert_eq!(dec_422.payment.stage, PaymentStage::Open);
    assert_eq!(dec_422.escalations.len(), 1);
    assert_eq!(
        dec_422.escalations[0].kind,
        EscalationKind::ProviderInstructionFailed
    );
}

#[test]
fn capture_zero_void_failed_stages_and_refund_rules() {
    let t0 = ts("2026-03-02T10:15:00Z");
    let cut_off = ts("2026-03-03T20:00:00Z");
    let p = payment::open_payment("O-1001".to_owned(), "CUST-1".to_owned(), 2491, cut_off);
    let (awaiting, _) = payment::initiate_attempt(Some(&p), "CUST-1", "pm-1", t0, 60).unwrap();
    let authorized =
        payment::settle_attempt_reply(&awaiting, &ProviderReply::Accepted, t0, 10).payment;

    assert_eq!(
        payment::initiate_attempt(Some(&authorized), "CUST-1", "pm-2", t0, 60),
        Err(AttemptRefusal::PaymentClosedToAttempts("authorized"))
    );

    let over = payment::start_capture(&authorized, 2492, t0);
    assert_eq!(over.payment.stage, PaymentStage::Authorized);
    assert_eq!(
        over.escalations[0].kind,
        EscalationKind::CaptureAboveAuthorization
    );

    let uncap_ref = payment::handle_refund_granted(&authorized, "REF-1", 100, t0);
    assert_eq!(
        uncap_ref.escalations[0].kind,
        EscalationKind::RefundOnUncapturedPayment
    );

    let zero_cap = payment::start_capture(&authorized, 0, t0);
    assert_eq!(
        zero_cap.instructions,
        vec![ProviderInstruction::Void {
            id: "VOID-O-1001".to_owned(),
            order_number: "O-1001".to_owned(),
        }]
    );
    let zero_settled =
        payment::settle_capture_reply(&zero_cap.payment, &ProviderReply::Accepted, t0);
    assert_eq!(
        zero_settled.events,
        vec![BillingEvent::PaymentCaptured {
            order_number: "O-1001".to_owned(),
            captured_amount_cents: 0,
            released_amount_cents: 2491,
            occurred_at: t0,
        }]
    );

    let cap_started = payment::start_capture(&authorized, 2379, t0);
    assert_eq!(
        cap_started.instructions,
        vec![ProviderInstruction::Capture {
            id: "CAP-O-1001".to_owned(),
            order_number: "O-1001".to_owned(),
            amount_cents: 2379,
        }]
    );
    let cap_failed = payment::settle_capture_reply(
        &cap_started.payment,
        &ProviderReply::Declined("card expired".to_owned()),
        t0,
    );
    assert_eq!(
        cap_failed.payment.stage,
        PaymentStage::CaptureFailed {
            final_total_cents: 2379,
            instruction_id: "CAP-O-1001".to_owned(),
            held_refunds: Vec::new(),
        }
    );
    assert!(!cap_failed.payment.is_unsettled());
    let ref_on_failed = payment::handle_refund_granted(&cap_failed.payment, "REF-1", 109, t0);
    assert_eq!(
        ref_on_failed.escalations[0].kind,
        EscalationKind::RefundOnUncapturedPayment
    );

    let void_started = payment::handle_order_cancelled(&authorized, t0);
    let void_failed = payment::settle_void_reply(
        &void_started.payment,
        &ProviderReply::PermanentError {
            status: 422,
            reason: "cannot void".to_owned(),
        },
        t0,
    );
    assert_eq!(
        void_failed.payment.stage,
        PaymentStage::VoidFailed {
            instruction_id: "VOID-O-1001".to_owned(),
        }
    );
    assert!(!void_failed.payment.is_unsettled());

    let held = payment::handle_refund_granted(&cap_started.payment, "REF-1", 109, t0).payment;
    assert_eq!(
        held.stage,
        PaymentStage::Capturing {
            final_total_cents: 2379,
            instruction_id: "CAP-O-1001".to_owned(),
            held_refunds: vec![HeldRefund {
                reference: "REF-1".to_owned(),
                amount_cents: 109,
            }],
        }
    );
    let cap_done = payment::settle_capture_reply(&held, &ProviderReply::Accepted, t0);
    assert_eq!(
        cap_done.events,
        vec![BillingEvent::PaymentCaptured {
            order_number: "O-1001".to_owned(),
            captured_amount_cents: 2379,
            released_amount_cents: 112,
            occurred_at: t0,
        }]
    );
    assert_eq!(
        cap_done.instructions,
        vec![ProviderInstruction::PayOut {
            id: "REF-1".to_owned(),
            order_number: "O-1001".to_owned(),
            refund_reference: "REF-1".to_owned(),
            amount_cents: 109,
        }]
    );

    let ref_paid =
        payment::settle_refund_reply(&cap_done.payment, "REF-1", &ProviderReply::Accepted, t0);
    assert_eq!(
        ref_paid.events,
        vec![BillingEvent::PaymentRefunded {
            order_number: "O-1001".to_owned(),
            refund_reference: "REF-1".to_owned(),
            amount_cents: 109,
            cumulative_refunded_cents: 109,
            occurred_at: t0,
        }]
    );
    assert!(!ref_paid.payment.is_unsettled());

    let ref_over = payment::handle_refund_granted(&ref_paid.payment, "REF-2", 2271, t0);
    assert_eq!(
        ref_over.escalations[0].kind,
        EscalationKind::RefundAboveCapture
    );

    let ref2_started = payment::handle_refund_granted(&ref_paid.payment, "REF-2", 100, t0);
    let ref2_failed = payment::settle_refund_reply(
        &ref2_started.payment,
        "REF-2",
        &ProviderReply::Declined("closed account".to_owned()),
        t0,
    );
    assert_eq!(
        ref2_failed.payment.stage,
        PaymentStage::Captured {
            captured_cents: 2379,
            released_cents: 112,
            refunds: vec![
                BillingRefund {
                    reference: "REF-1".to_owned(),
                    amount_cents: 109,
                    state: RefundState::Paid,
                },
                BillingRefund {
                    reference: "REF-2".to_owned(),
                    amount_cents: 100,
                    state: RefundState::Failed,
                },
            ],
        }
    );
    assert!(!ref2_failed.payment.is_unsettled());

    let cap_clean =
        payment::settle_capture_reply(&cap_started.payment, &ProviderReply::Accepted, t0).payment;
    let pend1 = payment::handle_refund_granted(&cap_clean, "REF-P1", 1500, t0);
    assert!(pend1.escalations.is_empty());
    let pend2 = payment::handle_refund_granted(&pend1.payment, "REF-P2", 879, t0);
    assert!(pend2.escalations.is_empty());
    let pend_over = payment::handle_refund_granted(&pend2.payment, "REF-P3", 1, t0);
    assert!(pend_over.instructions.is_empty());
    assert_eq!(
        pend_over.escalations[0].kind,
        EscalationKind::RefundAboveCapture
    );

    let lapsed = payment::lapse(&p, cut_off);
    assert_eq!(lapsed.payment.stage, PaymentStage::Lapsed);
    assert_eq!(
        lapsed.events,
        vec![BillingEvent::PaymentLapsed {
            order_number: "O-1001".to_owned(),
            occurred_at: cut_off,
        }]
    );
    assert_eq!(
        payment::handle_order_cancelled(&p, t0).payment.stage,
        PaymentStage::Closed
    );
    let void_ok = payment::settle_void_reply(&void_started.payment, &ProviderReply::Accepted, t0);
    assert_eq!(
        void_ok.payment.stage,
        PaymentStage::Voided {
            released_cents: 2491
        }
    );
    assert_eq!(
        void_ok.events,
        vec![BillingEvent::PaymentVoided {
            order_number: "O-1001".to_owned(),
            released_amount_cents: 2491,
            occurred_at: t0,
        }]
    );
}

// --- Additional domain regression guards ---

#[test]
fn capturing_404_reissues_void_for_zero_total_and_capture_for_positive_total() {
    let t0 = ts("2026-03-04T07:40:01Z");
    let t_retry = ts("2026-03-04T07:40:10Z");
    let auth = authorized_2491();

    // Zero final total: 404 during Capturing re-issues Void under VOID-O-1001
    let zero_start = payment::start_capture(&auth, 0, t0);
    let zero_404 =
        payment::settle_capture_reply(&zero_start.payment, &ProviderReply::NotFound, t_retry);
    assert_eq!(zero_404.payment.stage, zero_start.payment.stage);
    assert!(zero_404.events.is_empty());
    assert!(zero_404.escalations.is_empty());
    assert_eq!(
        zero_404.instructions,
        vec![ProviderInstruction::Void {
            id: "VOID-O-1001".to_owned(),
            order_number: "O-1001".to_owned(),
        }]
    );

    // Positive final total: 404 during Capturing re-issues Capture under CAP-O-1001
    let pos_start = payment::start_capture(&auth, 2379, t0);
    let pos_404 =
        payment::settle_capture_reply(&pos_start.payment, &ProviderReply::NotFound, t_retry);
    assert_eq!(pos_404.payment.stage, pos_start.payment.stage);
    assert!(pos_404.events.is_empty());
    assert!(pos_404.escalations.is_empty());
    assert_eq!(
        pos_404.instructions,
        vec![ProviderInstruction::Capture {
            id: "CAP-O-1001".to_owned(),
            order_number: "O-1001".to_owned(),
            amount_cents: 2379,
        }]
    );
}

#[test]
fn duplicate_held_refund_during_capturing_is_no_op() {
    let t0 = ts("2026-03-04T07:40:01Z");
    let cap_started = payment::start_capture(&authorized_2491(), 2379, t0);

    let first_hold = payment::handle_refund_granted(&cap_started.payment, "REF-1", 109, t0);
    assert!(first_hold.events.is_empty());
    assert!(first_hold.instructions.is_empty());
    assert!(first_hold.escalations.is_empty());
    let expected_stage = PaymentStage::Capturing {
        final_total_cents: 2379,
        instruction_id: "CAP-O-1001".to_owned(),
        held_refunds: vec![HeldRefund {
            reference: "REF-1".to_owned(),
            amount_cents: 109,
        }],
    };
    assert_eq!(first_hold.payment.stage, expected_stage);

    // Repeating Refund Granted for REF-1 while still Capturing must be a complete no-op
    let dup_hold = payment::handle_refund_granted(&first_hold.payment, "REF-1", 109, t0);
    assert_eq!(dup_hold.payment, first_hold.payment);
    assert!(dup_hold.events.is_empty());
    assert!(dup_hold.instructions.is_empty());
    assert!(dup_hold.escalations.is_empty());

    // Once capture settles, strictly one PayOutInstruction is emitted for REF-1
    let settled = payment::settle_capture_reply(&dup_hold.payment, &ProviderReply::Accepted, t0);
    assert_eq!(
        settled.instructions,
        vec![ProviderInstruction::PayOut {
            id: "REF-1".to_owned(),
            order_number: "O-1001".to_owned(),
            refund_reference: "REF-1".to_owned(),
            amount_cents: 109,
        }]
    );
}

#[test]
fn voiding_404_reissues_same_void_instruction_without_mutating_stage() {
    let t0 = ts("2026-03-03T19:00:00Z");
    let t_retry = ts("2026-03-03T19:00:05Z");
    let auth = authorized_2491();

    let void_started = payment::handle_order_cancelled(&auth, t0);
    assert_eq!(
        void_started.instructions,
        vec![ProviderInstruction::Void {
            id: "VOID-O-1001".to_owned(),
            order_number: "O-1001".to_owned(),
        }]
    );

    let void_404 =
        payment::settle_void_reply(&void_started.payment, &ProviderReply::NotFound, t_retry);
    assert_eq!(void_404.payment.stage, void_started.payment.stage);
    assert!(void_404.events.is_empty());
    assert!(void_404.escalations.is_empty());
    assert_eq!(
        void_404.instructions,
        vec![ProviderInstruction::Void {
            id: "VOID-O-1001".to_owned(),
            order_number: "O-1001".to_owned(),
        }]
    );
}

#[test]
fn payout_404_reissues_same_payout_instruction_without_mutating_refund_state() {
    let t0 = ts("2026-03-04T07:40:01Z");
    let t_refund = ts("2026-03-05T09:00:00Z");
    let t_retry = ts("2026-03-05T09:00:05Z");

    let cap_started = payment::start_capture(&authorized_2491(), 2379, t0);
    let captured =
        payment::settle_capture_reply(&cap_started.payment, &ProviderReply::Accepted, t0);
    let payout_started = payment::handle_refund_granted(&captured.payment, "REF-1", 109, t_refund);
    assert_eq!(
        payout_started.instructions,
        vec![ProviderInstruction::PayOut {
            id: "REF-1".to_owned(),
            order_number: "O-1001".to_owned(),
            refund_reference: "REF-1".to_owned(),
            amount_cents: 109,
        }]
    );

    let payout_404 = payment::settle_refund_reply(
        &payout_started.payment,
        "REF-1",
        &ProviderReply::NotFound,
        t_retry,
    );
    assert_eq!(payout_404.payment.stage, payout_started.payment.stage);
    assert!(payout_404.events.is_empty());
    assert!(payout_404.escalations.is_empty());
    assert_eq!(
        payout_404.instructions,
        vec![ProviderInstruction::PayOut {
            id: "REF-1".to_owned(),
            order_number: "O-1001".to_owned(),
            refund_reference: "REF-1".to_owned(),
            amount_cents: 109,
        }]
    );
}

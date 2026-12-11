//! Exhaustive domain rule and invariant unit tests covering every KB `# Examples` row (BR-NTF-001..BR-NTF-003).
//! @implements BR-NTF-001, BR-NTF-002, BR-NTF-003, NTF-R001, NTF-R002, NTF-R003, NTF-R004, NTF-R006, NTF-R007, NTF-R009

use chrono::{DateTime, Utc};
use notifications_domain::recipient::{
    self, ActionWindow, LetterKind, Recipient, RecipientStanding,
};

fn ts(s: &str) -> DateTime<Utc> {
    clock::parse_rfc3339_utc(s).unwrap()
}

fn active_recipient() -> Recipient {
    let (r, _) = recipient::on_order_placed(
        None,
        "O-1001",
        "e-0",
        "ada@example.com",
        2471,
        2491,
        ts("2026-03-03T20:00:00Z"),
        ts("2026-03-02T10:15:00Z"),
    );
    r
}

fn cancelled_recipient() -> Recipient {
    let (r, _) = recipient::on_order_cancelled(
        Some(&active_recipient()),
        "O-1001",
        "e-can",
        "customer-request",
        ts("2026-03-03T18:00:00Z"),
    );
    r.expect("active recipient cancels to OfCancelledOrder")
}

// --- BR-NTF-001 (3 rows) ---

#[test]
fn br_ntf_001_row_1_absent_payment_declined_held_in_unknown() {
    let (r, letters) = recipient::on_payment_declined(
        None,
        "O-1001",
        "e-decl",
        "insufficient funds",
        ts("2026-03-02T10:17:00Z"),
    );
    assert!(letters.is_empty());
    assert!(matches!(
        r.standing,
        RecipientStanding::Unknown { ref waiting } if waiting.len() == 1
    ));
}

#[test]
fn br_ntf_001_row_2_unknown_flushes_on_order_placed_in_order() {
    let (u, _) = recipient::on_payment_declined(
        None,
        "O-1001",
        "e-decl",
        "insufficient funds",
        ts("2026-03-02T10:17:00Z"),
    );
    let (r, letters) = recipient::on_order_placed(
        Some(&u),
        "O-1001",
        "e-placed",
        "ada@example.com",
        2471,
        2491,
        ts("2026-03-03T20:00:00Z"),
        ts("2026-03-02T10:15:00Z"),
    );
    assert!(matches!(
        r.standing,
        RecipientStanding::Active { ref email_address, .. } if email_address == "ada@example.com"
    ));
    assert_eq!(letters.len(), 2);
    assert_eq!(letters[0].kind, LetterKind::AwaitingPayment);
    assert_eq!(letters[1].kind, LetterKind::AttemptDeclined);
}

#[test]
fn br_ntf_001_row_3_absent_order_placed_becomes_active_and_composes_awaiting() {
    let (r, letters) = recipient::on_order_placed(
        None,
        "O-1001",
        "e-placed",
        "ada@example.com",
        2471,
        2491,
        ts("2026-03-03T20:00:00Z"),
        ts("2026-03-02T10:15:00Z"),
    );
    assert!(matches!(
        r.standing,
        RecipientStanding::Active { ref email_address, .. } if email_address == "ada@example.com"
    ));
    assert_eq!(letters.len(), 1);
    assert_eq!(letters[0].kind, LetterKind::AwaitingPayment);
}

// --- BR-NTF-002 (6 rows) ---

#[test]
fn br_ntf_002_row_1_active_order_cancelled_transitions_and_composes_cancelled() {
    let (r_opt, letters) = recipient::on_order_cancelled(
        Some(&active_recipient()),
        "O-1001",
        "e-can",
        "customer-request",
        ts("2026-03-03T18:00:00Z"),
    );
    let r = r_opt.unwrap();
    assert!(matches!(
        r.standing,
        RecipientStanding::OfCancelledOrder { .. }
    ));
    assert_eq!(letters.len(), 1);
    assert_eq!(letters[0].kind, LetterKind::Cancelled);
}

#[test]
fn br_ntf_002_row_2_cancelled_suppresses_shipment_dispatched() {
    let (r, letters) = recipient::on_shipment_dispatched(
        Some(&cancelled_recipient()),
        "O-1001",
        "e-disp",
        "C-1",
        "TRACK-22",
        ts("2026-03-04T08:30:00Z"),
    );
    assert!(matches!(
        r.standing,
        RecipientStanding::OfCancelledOrder { .. }
    ));
    assert!(letters.is_empty());
}

#[test]
fn br_ntf_002_row_3_cancelled_suppresses_shipment_delivered() {
    let (r, letters) = recipient::on_shipment_delivered(
        Some(&cancelled_recipient()),
        "O-1001",
        "e-del",
        ts("2026-03-04T11:20:00Z"),
        ts("2026-03-04T11:20:00Z"),
    );
    assert!(matches!(
        r.standing,
        RecipientStanding::OfCancelledOrder { .. }
    ));
    assert!(letters.is_empty());
}

#[test]
fn br_ntf_002_row_4_cancelled_suppresses_payment_declined() {
    let (r, letters) = recipient::on_payment_declined(
        Some(&cancelled_recipient()),
        "O-1001",
        "e-decl",
        "card",
        ts("2026-03-03T19:00:00Z"),
    );
    assert!(matches!(
        r.standing,
        RecipientStanding::OfCancelledOrder { .. }
    ));
    assert!(letters.is_empty());
}

#[test]
fn br_ntf_002_row_5_cancelled_never_suppresses_payment_refunded() {
    let (r, letters) = recipient::on_payment_refunded(
        Some(&cancelled_recipient()),
        "O-1001",
        "e-ref",
        109,
        ts("2026-03-05T09:00:01Z"),
    );
    assert!(matches!(
        r.standing,
        RecipientStanding::OfCancelledOrder { .. }
    ));
    assert_eq!(letters.len(), 1);
    assert_eq!(letters[0].kind, LetterKind::Refunded);
}

#[test]
fn br_ntf_002_row_6_active_dispatched_then_cancelled_composes_both_in_order() {
    let (r1, ls1) = recipient::on_shipment_dispatched(
        Some(&active_recipient()),
        "O-1001",
        "e-disp",
        "C-1",
        "TRACK-22",
        ts("2026-03-04T08:30:00Z"),
    );
    assert_eq!(ls1.len(), 1);
    assert_eq!(ls1[0].kind, LetterKind::Dispatched);

    let (r2_opt, ls2) = recipient::on_order_cancelled(
        Some(&r1),
        "O-1001",
        "e-can",
        "customer-request",
        ts("2026-03-04T08:31:00Z"),
    );
    let r2 = r2_opt.unwrap();
    assert!(matches!(
        r2.standing,
        RecipientStanding::OfCancelledOrder { .. }
    ));
    assert_eq!(ls2.len(), 1);
    assert_eq!(ls2[0].kind, LetterKind::Cancelled);
}

// --- BR-NTF-003 (5 rows: GMT winter & BST summer exact boundaries) ---

#[test]
fn br_ntf_003_row_1_winter_1s_before_cutoff_open() {
    let co = ts("2026-03-03T20:00:00Z");
    let w = recipient::classify_window(co, ts("2026-03-03T19:59:59Z"));
    assert_eq!(w, ActionWindow::OpenUntil(co));
    assert_eq!(
        recipient::window_phrase(w),
        "open until 2026-03-03 20:00:00 GMT"
    );
}

#[test]
fn br_ntf_003_row_2_winter_at_exact_cutoff_closed() {
    let co = ts("2026-03-03T20:00:00Z");
    assert_eq!(
        recipient::classify_window(co, ts("2026-03-03T20:00:00Z")),
        ActionWindow::Closed
    );
}

#[test]
fn br_ntf_003_row_3_winter_after_cutoff_closed() {
    let co = ts("2026-03-03T20:00:00Z");
    assert_eq!(
        recipient::classify_window(co, ts("2026-03-03T20:01:00Z")),
        ActionWindow::Closed
    );
}

#[test]
fn br_ntf_003_row_4_summer_bst_1s_before_cutoff_open() {
    let co = ts("2026-07-03T19:00:00Z");
    let w = recipient::classify_window(co, ts("2026-07-03T18:59:59Z"));
    assert_eq!(w, ActionWindow::OpenUntil(co));
    assert_eq!(
        recipient::window_phrase(w),
        "open until 2026-07-03 20:00:00 BST"
    );
}

#[test]
fn br_ntf_003_row_5_summer_bst_at_exact_cutoff_closed() {
    let co = ts("2026-07-03T19:00:00Z");
    assert_eq!(
        recipient::classify_window(co, ts("2026-07-03T19:00:00Z")),
        ActionWindow::Closed
    );
}

// --- recipient_test parity (2 tests) ---

#[test]
fn waiting_news_cancellation_suppression_and_window_wording() {
    let cut_off = ts("2026-03-03T20:00:00Z");
    let t_before = ts("2026-03-03T19:59:59Z");
    let t_at_co = ts("2026-03-03T20:00:00Z");

    assert_eq!(
        recipient::classify_window(cut_off, t_before),
        ActionWindow::OpenUntil(cut_off)
    );
    assert_eq!(
        recipient::classify_window(cut_off, t_at_co),
        ActionWindow::Closed
    );

    let (unknown_r, early_letters) =
        recipient::on_payment_declined(None, "O-1001", "e-decl-1", "insufficient funds", t_at_co);
    assert!(early_letters.is_empty());

    let (active_r, flushed_letters) = recipient::on_order_placed(
        Some(&unknown_r),
        "O-1001",
        "e-placed",
        "ada@example.com",
        2471,
        2491,
        cut_off,
        t_before,
    );
    assert_eq!(flushed_letters.len(), 2);
    assert_eq!(flushed_letters[0].kind, LetterKind::AwaitingPayment);
    assert_eq!(flushed_letters[1].kind, LetterKind::AttemptDeclined);
    assert!(flushed_letters[1].body.contains("closed"));

    let (_, conf_letters) =
        recipient::on_order_confirmed(Some(&active_r), "O-1001", "e-conf", t_before);
    assert_eq!(conf_letters.len(), 1);
    assert_eq!(conf_letters[0].kind, LetterKind::Confirmed);
    assert!(
        conf_letters[0]
            .body
            .contains("open until 2026-03-03 20:00:00 GMT")
    );

    let (cancelled_opt, cancel_letters) = recipient::on_order_cancelled(
        Some(&active_r),
        "O-1001",
        "e-cancel",
        "customer-request",
        t_before,
    );
    let cancelled_r = cancelled_opt.unwrap();
    assert_eq!(cancel_letters.len(), 1);
    assert_eq!(cancel_letters[0].kind, LetterKind::Cancelled);

    let (_, sup_decl) =
        recipient::on_payment_declined(Some(&cancelled_r), "O-1001", "e-decl-2", "card", t_before);
    assert!(sup_decl.is_empty());
    let (_, sup_disp) = recipient::on_shipment_dispatched(
        Some(&cancelled_r),
        "O-1001",
        "e-disp",
        "C-1",
        "TRACK-1",
        t_before,
    );
    assert!(sup_disp.is_empty());
    let (_, sup_del) =
        recipient::on_shipment_delivered(Some(&cancelled_r), "O-1001", "e-del", t_before, t_before);
    assert!(sup_del.is_empty());
    let (_, ref_letters) =
        recipient::on_payment_refunded(Some(&cancelled_r), "O-1001", "e-ref", 109, t_before);
    assert_eq!(ref_letters.len(), 1);
    assert_eq!(ref_letters[0].kind, LetterKind::Refunded);
}

#[test]
fn multiple_waiting_news_flushed_in_arrival_order() {
    let cut_off = ts("2026-03-03T20:00:00Z");
    let t1 = ts("2026-03-02T10:16:00Z");
    let t2 = ts("2026-03-02T10:17:00Z");
    let t3 = ts("2026-03-02T10:18:00Z");
    let t_placed = ts("2026-03-02T10:15:00Z");

    let (u1, l1) = recipient::on_payment_declined(None, "O-WAIT", "e-d1", "card expired", t1);
    assert!(l1.is_empty());
    let (u2, l2) =
        recipient::on_payment_declined(Some(&u1), "O-WAIT", "e-d2", "insufficient funds", t2);
    assert!(l2.is_empty());
    let (u3, l3) = recipient::on_payment_refunded(Some(&u2), "O-WAIT", "e-r1", 109, t3);
    assert!(l3.is_empty());

    let (_, flushed) = recipient::on_order_placed(
        Some(&u3),
        "O-WAIT",
        "e-p",
        "ada@example.com",
        2471,
        2491,
        cut_off,
        t_placed,
    );
    assert_eq!(flushed.len(), 4);
    assert_eq!(flushed[0].kind, LetterKind::AwaitingPayment);
    assert_eq!(flushed[1].kind, LetterKind::AttemptDeclined);
    assert!(flushed[1].body.contains("card expired"));
    assert_eq!(flushed[2].kind, LetterKind::AttemptDeclined);
    assert!(flushed[2].body.contains("insufficient funds"));
    assert_eq!(flushed[3].kind, LetterKind::Refunded);
    assert!(flushed[3].body.contains("1.09"));
}

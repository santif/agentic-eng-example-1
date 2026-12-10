//! Deterministic Notifications business rule example verification (BR-NTF-001..003, 14 rows).
//! @implements ADR-0010, BR-NTF-001, BR-NTF-002, BR-NTF-003

use notifications_domain::recipient::{self, ActionWindow, LetterKind, RecipientStanding};

use crate::{RuleOutcome, ensure, rule, ts};

pub(crate) fn run_rules() -> Vec<RuleOutcome> {
    vec![
        // BR-NTF-001: 3 rows
        rule("BR-NTF-001", |r| {
            r.row(1, "| Absent | `Payment Declined` | `unknown` (waiting: `[Payment Declined]`) | None |", || {
                let (rec, letters) = recipient::on_payment_declined(
                    None,
                    "O-1001",
                    "E-1",
                    "insufficient funds",
                    ts("2026-03-02T10:16:00Z"),
                );
                ensure!(
                    matches!(rec.standing, RecipientStanding::Unknown { ref waiting } if waiting.len() == 1),
                    "absent recipient + PaymentDeclined -> Unknown with 1 waiting news"
                );
                ensure!(letters.is_empty(), "must compose zero letters while Unknown");
                Ok(())
            });
            r.row(2, "| `unknown` (waiting: `[Payment Declined]`) | `Order Placed` | `active` | `awaiting payment`, `attempt declined` |", || {
                let (unk, _) = recipient::on_payment_declined(
                    None,
                    "O-1001",
                    "E-1",
                    "insufficient funds",
                    ts("2026-03-02T10:16:00Z"),
                );
                let (active, letters) = recipient::on_order_placed(
                    Some(&unk),
                    "O-1001",
                    "E-2",
                    "ada@example.com",
                    2471,
                    2491,
                    ts("2026-03-03T20:00:00Z"),
                    ts("2026-03-02T10:15:00Z"),
                );
                ensure!(
                    matches!(active.standing, RecipientStanding::Active { .. }),
                    "Unknown + OrderPlaced -> Active"
                );
                let kinds: Vec<LetterKind> = letters.iter().map(|l| l.kind).collect();
                ensure!(
                    kinds == vec![LetterKind::AwaitingPayment, LetterKind::AttemptDeclined],
                    "flushed letters must be [AwaitingPayment, AttemptDeclined]"
                );
                Ok(())
            });
            r.row(
                3,
                "| Absent | `Order Placed` | `active` | `awaiting payment` |",
                || {
                    let (active, letters) = recipient::on_order_placed(
                        None,
                        "O-1001",
                        "E-1",
                        "ada@example.com",
                        2471,
                        2491,
                        ts("2026-03-03T20:00:00Z"),
                        ts("2026-03-02T10:15:00Z"),
                    );
                    ensure!(
                        matches!(active.standing, RecipientStanding::Active { .. }),
                        "absent + OrderPlaced -> Active"
                    );
                    ensure!(
                        letters.len() == 1 && letters[0].kind == LetterKind::AwaitingPayment,
                        "must compose single AwaitingPayment letter"
                    );
                    Ok(())
                },
            );
        }),
        // BR-NTF-002: 6 rows
        rule("BR-NTF-002", |r| {
            let make_active = || {
                recipient::on_order_placed(
                    None,
                    "O-1001",
                    "E-0",
                    "ada@example.com",
                    2471,
                    2491,
                    ts("2026-03-03T20:00:00Z"),
                    ts("2026-03-02T10:15:00Z"),
                )
                .0
            };
            let make_cancelled = || {
                let active = make_active();
                recipient::on_order_cancelled(
                    Some(&active),
                    "O-1001",
                    "E-CAN",
                    "customer-request",
                    ts("2026-03-03T19:00:00Z"),
                )
                .0
                .expect("cancelled recipient")
            };

            r.row(
                1,
                "| `active` | `Order Cancelled` | `of cancelled order` | `cancelled` |",
                || {
                    let active = make_active();
                    let (cancelled, letters) = recipient::on_order_cancelled(
                        Some(&active),
                        "O-1001",
                        "E-1",
                        "customer-request",
                        ts("2026-03-03T19:00:00Z"),
                    );
                    let cancelled = cancelled.ok_or("expected cancelled recipient")?;
                    ensure!(
                        matches!(
                            cancelled.standing,
                            RecipientStanding::OfCancelledOrder { .. }
                        ),
                        "active + OrderCancelled -> OfCancelledOrder"
                    );
                    ensure!(
                        letters.len() == 1 && letters[0].kind == LetterKind::Cancelled,
                        "must compose Cancelled letter"
                    );
                    Ok(())
                },
            );
            r.row(
                2,
                "| `of cancelled order` | `Shipment Dispatched` | `of cancelled order` | None |",
                || {
                    let cancelled = make_cancelled();
                    let (next, letters) = recipient::on_shipment_dispatched(
                        Some(&cancelled),
                        "O-1001",
                        "E-2",
                        "C-1",
                        "TRACK-22",
                        ts("2026-03-04T08:30:00Z"),
                    );
                    ensure!(
                        matches!(next.standing, RecipientStanding::OfCancelledOrder { .. }),
                        "stage stays OfCancelledOrder"
                    );
                    ensure!(letters.is_empty(), "ShipmentDispatched must be suppressed");
                    Ok(())
                },
            );
            r.row(
                3,
                "| `of cancelled order` | `Shipment Delivered` | `of cancelled order` | None |",
                || {
                    let cancelled = make_cancelled();
                    let (next, letters) = recipient::on_shipment_delivered(
                        Some(&cancelled),
                        "O-1001",
                        "E-3",
                        ts("2026-03-04T11:20:00Z"),
                        ts("2026-03-04T11:20:00Z"),
                    );
                    ensure!(
                        matches!(next.standing, RecipientStanding::OfCancelledOrder { .. }),
                        "stage stays OfCancelledOrder"
                    );
                    ensure!(letters.is_empty(), "ShipmentDelivered must be suppressed");
                    Ok(())
                },
            );
            r.row(
                4,
                "| `of cancelled order` | `Payment Declined` | `of cancelled order` | None |",
                || {
                    let cancelled = make_cancelled();
                    let (next, letters) = recipient::on_payment_declined(
                        Some(&cancelled),
                        "O-1001",
                        "E-4",
                        "declined",
                        ts("2026-03-03T19:05:00Z"),
                    );
                    ensure!(
                        matches!(next.standing, RecipientStanding::OfCancelledOrder { .. }),
                        "stage stays OfCancelledOrder"
                    );
                    ensure!(letters.is_empty(), "PaymentDeclined must be suppressed");
                    Ok(())
                },
            );
            r.row(
                5,
                "| `of cancelled order` | `Payment Refunded` | `of cancelled order` | `refunded` |",
                || {
                    let cancelled = make_cancelled();
                    let (next, letters) = recipient::on_payment_refunded(
                        Some(&cancelled),
                        "O-1001",
                        "E-5",
                        109,
                        ts("2026-03-05T09:00:00Z"),
                    );
                    ensure!(
                        matches!(next.standing, RecipientStanding::OfCancelledOrder { .. }),
                        "stage stays OfCancelledOrder"
                    );
                    ensure!(
                        letters.len() == 1 && letters[0].kind == LetterKind::Refunded,
                        "PaymentRefunded must still compose Refunded letter"
                    );
                    Ok(())
                },
            );
            r.row(6, "| `active` | `Shipment Dispatched`, then `Order Cancelled` | `of cancelled order` | `dispatched`, then `cancelled` |", || {
                let active = make_active();
                let (after_disp, l1) = recipient::on_shipment_dispatched(
                    Some(&active),
                    "O-1001",
                    "E-6A",
                    "C-1",
                    "TRACK-22",
                    ts("2026-03-04T08:30:00Z"),
                );
                let (after_can, l2) = recipient::on_order_cancelled(
                    Some(&after_disp),
                    "O-1001",
                    "E-6B",
                    "customer-request",
                    ts("2026-03-04T08:31:00Z"),
                );
                let after_can = after_can.ok_or("expected cancelled recipient")?;
                ensure!(
                    matches!(
                        after_can.standing,
                        RecipientStanding::OfCancelledOrder { .. }
                    ),
                    "final stage must be OfCancelledOrder"
                );
                ensure!(
                    l1.len() == 1
                        && l1[0].kind == LetterKind::Dispatched
                        && l2.len() == 1
                        && l2[0].kind == LetterKind::Cancelled,
                    "must compose Dispatched then Cancelled"
                );
                Ok(())
            });
        }),
        // BR-NTF-003: 5 rows
        rule("BR-NTF-003", |r| {
            r.row(1, "| `2026-03-03T20:00:00Z` | `2026-03-03T19:59:59Z` | `open until 2026-03-03T20:00:00Z` |", || {
                let co = ts("2026-03-03T20:00:00Z");
                ensure!(
                    recipient::classify_window(co, ts("2026-03-03T19:59:59Z"))
                        == ActionWindow::OpenUntil(co),
                    "19:59:59Z < 20:00:00Z must be OpenUntil"
                );
                Ok(())
            });
            r.row(
                2,
                "| `2026-03-03T20:00:00Z` | `2026-03-03T20:00:00Z` | `closed` |",
                || {
                    let co = ts("2026-03-03T20:00:00Z");
                    ensure!(
                        recipient::classify_window(co, ts("2026-03-03T20:00:00Z"))
                            == ActionWindow::Closed,
                        "20:00:00Z == 20:00:00Z must be Closed"
                    );
                    Ok(())
                },
            );
            r.row(
                3,
                "| `2026-03-03T20:00:00Z` | `2026-03-03T20:01:00Z` | `closed` |",
                || {
                    let co = ts("2026-03-03T20:00:00Z");
                    ensure!(
                        recipient::classify_window(co, ts("2026-03-03T20:01:00Z"))
                            == ActionWindow::Closed,
                        "20:01:00Z > 20:00:00Z must be Closed"
                    );
                    Ok(())
                },
            );
            r.row(4, "| `2026-07-03T19:00:00Z` | `2026-07-03T18:59:59Z` | `open until 2026-07-03T19:00:00Z` |", || {
                let co = ts("2026-07-03T19:00:00Z");
                ensure!(
                    recipient::classify_window(co, ts("2026-07-03T18:59:59Z"))
                        == ActionWindow::OpenUntil(co),
                    "BST 18:59:59Z < 19:00:00Z must be OpenUntil"
                );
                Ok(())
            });
            r.row(
                5,
                "| `2026-07-03T19:00:00Z` | `2026-07-03T19:00:00Z` | `closed` |",
                || {
                    let co = ts("2026-07-03T19:00:00Z");
                    ensure!(
                        recipient::classify_window(co, ts("2026-07-03T19:00:00Z"))
                            == ActionWindow::Closed,
                        "BST 19:00:00Z == 19:00:00Z must be Closed"
                    );
                    Ok(())
                },
            );
        }),
    ]
}

//! Notifications Recipient state machine, waiting news buffer, Shop-time window wording (BR-NTF-003),
//! and pure letter composition (NTF-R001..NTF-R009).
//! @implements BR-NTF-001, BR-NTF-002, BR-NTF-003, NTF-R001, NTF-R002, NTF-R003, NTF-R004, NTF-R005, NTF-R006, NTF-R007, NTF-R008, NTF-R009, FR-NTF-001, FR-NTF-002, FR-NTF-003, FR-NTF-004, FR-NTF-005, FR-NTF-006, FR-NTF-007, FR-NTF-008, FR-NTF-009

use chrono::{DateTime, Utc};
use chrono_tz::Europe::London;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionWindow {
    OpenUntil(DateTime<Utc>),
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaitingNews {
    PaymentDeclined {
        event_id: String,
        decline_reason: String,
        occurred_at: DateTime<Utc>,
    },
    PaymentRefunded {
        event_id: String,
        amount_cents: i64,
        occurred_at: DateTime<Utc>,
    },
    ShipmentDispatched {
        event_id: String,
        carrier_id: String,
        tracking_number: String,
        occurred_at: DateTime<Utc>,
    },
    ShipmentDelivered {
        event_id: String,
        delivered_at: DateTime<Utc>,
        occurred_at: DateTime<Utc>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecipientStanding {
    Unknown {
        waiting: Vec<WaitingNews>,
    },
    Active {
        email_address: String,
        order_cut_off: DateTime<Utc>,
    },
    OfCancelledOrder {
        email_address: String,
        order_cut_off: DateTime<Utc>,
    },
}

impl RecipientStanding {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Unknown { .. } => "unknown",
            Self::Active { .. } => "active",
            Self::OfCancelledOrder { .. } => "of-cancelled-order",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipient {
    pub order_number: String,
    pub version: i32,
    pub standing: RecipientStanding,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LetterKind {
    AwaitingPayment,
    AttemptDeclined,
    Confirmed,
    Cancelled,
    TotalFinalized,
    Dispatched,
    Delivered,
    Undelivered,
    Refunded,
}

impl LetterKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AwaitingPayment => "awaiting-payment",
            Self::AttemptDeclined => "attempt-declined",
            Self::Confirmed => "confirmed",
            Self::Cancelled => "cancelled",
            Self::TotalFinalized => "total-finalized",
            Self::Dispatched => "dispatched",
            Self::Delivered => "delivered",
            Self::Undelivered => "undelivered",
            Self::Refunded => "refunded",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationLetter {
    pub id: String,
    pub order_number: String,
    pub kind: LetterKind,
    pub event_id: String,
    pub recipient: String,
    pub subject: String,
    pub body: String,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinalizedQuantity {
    Grams(i64),
    Pieces(i64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinalizedLineSummary {
    pub product_code: String,
    pub picked_quantity: FinalizedQuantity,
    pub final_amount_cents: i64,
}

/// Classifies the customer action window against `order_cut_off` (BR-NTF-003).
pub fn classify_window(
    order_cut_off: DateTime<Utc>,
    event_occurred_at: DateTime<Utc>,
) -> ActionWindow {
    if event_occurred_at < order_cut_off {
        ActionWindow::OpenUntil(order_cut_off)
    } else {
        ActionWindow::Closed
    }
}

/// Renders the window wording in Shop local time (`Europe/London`, GMT/BST).
pub fn window_phrase(window: ActionWindow) -> String {
    match window {
        ActionWindow::OpenUntil(cut_off) => {
            format!("open until {}", clock::format_in_tz(London, cut_off))
        }
        ActionWindow::Closed => "closed".to_owned(),
    }
}

/// NTF-R001 Record recipient and awaiting-payment letter (+ flush waiting news in arrival order).
#[allow(clippy::too_many_arguments)]
pub fn on_order_placed(
    existing: Option<&Recipient>,
    order_number: &str,
    event_id: &str,
    email_address: &str,
    estimated_total_cents: i64,
    maximum_total_cents: i64,
    order_cut_off: DateTime<Utc>,
    occurred_at: DateTime<Utc>,
) -> (Recipient, Vec<NotificationLetter>) {
    if let Some(r) = existing
        && !matches!(r.standing, RecipientStanding::Unknown { .. })
    {
        return (r.clone(), Vec::new());
    }
    let (next_version, waiting) = match existing {
        Some(Recipient {
            version,
            standing: RecipientStanding::Unknown { waiting },
            ..
        }) => (version + 1, waiting.clone()),
        _ => (1, Vec::new()),
    };

    let active = Recipient {
        order_number: order_number.to_owned(),
        version: next_version,
        standing: RecipientStanding::Active {
            email_address: email_address.to_owned(),
            order_cut_off,
        },
    };
    let mut letters = vec![NotificationLetter {
        id: format!("letter-{order_number}-{event_id}"),
        order_number: order_number.to_owned(),
        kind: LetterKind::AwaitingPayment,
        event_id: event_id.to_owned(),
        recipient: email_address.to_owned(),
        subject: format!("Order {order_number} awaiting payment"),
        body: format!(
            "Estimated total: {}, maximum total: {}, cut-off: {}",
            format_money(estimated_total_cents),
            format_money(maximum_total_cents),
            clock::format_in_tz(London, order_cut_off)
        ),
        recorded_at: occurred_at,
    }];
    for item in waiting {
        letters.push(compose_waiting_letter(
            order_number,
            email_address,
            order_cut_off,
            &item,
        ));
    }
    (active, letters)
}

fn compose_waiting_letter(
    order_number: &str,
    email: &str,
    order_cut_off: DateTime<Utc>,
    item: &WaitingNews,
) -> NotificationLetter {
    match item {
        WaitingNews::PaymentDeclined {
            event_id,
            decline_reason,
            occurred_at,
        } => make_declined_letter(
            order_number,
            event_id,
            email,
            order_cut_off,
            decline_reason,
            *occurred_at,
        ),
        WaitingNews::PaymentRefunded {
            event_id,
            amount_cents,
            occurred_at,
        } => make_refunded_letter(order_number, event_id, email, *amount_cents, *occurred_at),
        WaitingNews::ShipmentDispatched {
            event_id,
            carrier_id,
            tracking_number,
            occurred_at,
        } => make_dispatched_letter(
            order_number,
            event_id,
            email,
            carrier_id,
            tracking_number,
            *occurred_at,
        ),
        WaitingNews::ShipmentDelivered {
            event_id,
            delivered_at,
            occurred_at,
        } => make_delivered_letter(order_number, event_id, email, *delivered_at, *occurred_at),
    }
}

/// NTF-R002 Compose payment-declined letter (BR-NTF-001, BR-NTF-002, BR-NTF-003).
pub fn on_payment_declined(
    existing: Option<&Recipient>,
    order_number: &str,
    event_id: &str,
    decline_reason: &str,
    occurred_at: DateTime<Utc>,
) -> (Recipient, Vec<NotificationLetter>) {
    let news = WaitingNews::PaymentDeclined {
        event_id: event_id.to_owned(),
        decline_reason: decline_reason.to_owned(),
        occurred_at,
    };
    match existing {
        None => (
            Recipient {
                order_number: order_number.to_owned(),
                version: 1,
                standing: RecipientStanding::Unknown {
                    waiting: vec![news],
                },
            },
            Vec::new(),
        ),
        Some(Recipient {
            version,
            standing: RecipientStanding::Unknown { waiting },
            ..
        }) => {
            let mut next_waiting = waiting.clone();
            next_waiting.push(news);
            (
                Recipient {
                    order_number: order_number.to_owned(),
                    version: version + 1,
                    standing: RecipientStanding::Unknown {
                        waiting: next_waiting,
                    },
                },
                Vec::new(),
            )
        }
        Some(
            r @ Recipient {
                standing:
                    RecipientStanding::Active {
                        email_address,
                        order_cut_off,
                    },
                ..
            },
        ) => (
            r.clone(),
            vec![make_declined_letter(
                order_number,
                event_id,
                email_address,
                *order_cut_off,
                decline_reason,
                occurred_at,
            )],
        ),
        Some(r) => (r.clone(), Vec::new()),
    }
}

/// NTF-R003 Compose order-confirmed letter (BR-NTF-003).
pub fn on_order_confirmed(
    existing: Option<&Recipient>,
    order_number: &str,
    event_id: &str,
    occurred_at: DateTime<Utc>,
) -> (Option<Recipient>, Vec<NotificationLetter>) {
    match existing {
        Some(
            r @ Recipient {
                standing:
                    RecipientStanding::Active {
                        email_address,
                        order_cut_off,
                    }
                    | RecipientStanding::OfCancelledOrder {
                        email_address,
                        order_cut_off,
                    },
                ..
            },
        ) => {
            let win = classify_window(*order_cut_off, occurred_at);
            (
                Some(r.clone()),
                vec![NotificationLetter {
                    id: format!("letter-{order_number}-{event_id}"),
                    order_number: order_number.to_owned(),
                    kind: LetterKind::Confirmed,
                    event_id: event_id.to_owned(),
                    recipient: email_address.clone(),
                    subject: format!("Order {order_number} confirmed"),
                    body: format!("Cancellation window is {}", window_phrase(win)),
                    recorded_at: occurred_at,
                }],
            )
        }
        other => (other.cloned(), Vec::new()),
    }
}

/// NTF-R004 Record cancellation and compose cancelled letter (BR-NTF-002).
pub fn on_order_cancelled(
    existing: Option<&Recipient>,
    order_number: &str,
    event_id: &str,
    cancellation_reason: &str,
    occurred_at: DateTime<Utc>,
) -> (Option<Recipient>, Vec<NotificationLetter>) {
    match existing {
        Some(Recipient {
            version,
            standing:
                RecipientStanding::Active {
                    email_address,
                    order_cut_off,
                },
            ..
        }) => {
            let updated = Recipient {
                order_number: order_number.to_owned(),
                version: version + 1,
                standing: RecipientStanding::OfCancelledOrder {
                    email_address: email_address.clone(),
                    order_cut_off: *order_cut_off,
                },
            };
            let letter = NotificationLetter {
                id: format!("letter-{order_number}-{event_id}"),
                order_number: order_number.to_owned(),
                kind: LetterKind::Cancelled,
                event_id: event_id.to_owned(),
                recipient: email_address.clone(),
                subject: format!("Order {order_number} cancelled"),
                body: format!("Reason: {cancellation_reason}; customer charge: 0.00"),
                recorded_at: occurred_at,
            };
            (Some(updated), vec![letter])
        }
        other => (other.cloned(), Vec::new()),
    }
}

/// NTF-R005 Compose order-total-finalized letter with picked quantities and zero-picked lines.
pub fn on_order_total_finalized(
    existing: Option<&Recipient>,
    order_number: &str,
    event_id: &str,
    lines: &[FinalizedLineSummary],
    final_total_cents: i64,
    occurred_at: DateTime<Utc>,
) -> (Option<Recipient>, Vec<NotificationLetter>) {
    match existing {
        Some(
            r @ Recipient {
                standing:
                    RecipientStanding::Active { email_address, .. }
                    | RecipientStanding::OfCancelledOrder { email_address, .. },
                ..
            },
        ) => {
            let body = if lines.is_empty() {
                format!("Final total: {}", format_money(final_total_cents))
            } else {
                let rendered: Vec<String> = lines.iter().map(format_finalized_line).collect();
                format!(
                    "Final total: {}; lines: {}",
                    format_money(final_total_cents),
                    rendered.join(", ")
                )
            };
            (
                Some(r.clone()),
                vec![NotificationLetter {
                    id: format!("letter-{order_number}-{event_id}"),
                    order_number: order_number.to_owned(),
                    kind: LetterKind::TotalFinalized,
                    event_id: event_id.to_owned(),
                    recipient: email_address.clone(),
                    subject: format!("Order {order_number} final total"),
                    body,
                    recorded_at: occurred_at,
                }],
            )
        }
        other => (other.cloned(), Vec::new()),
    }
}

fn format_finalized_line(line: &FinalizedLineSummary) -> String {
    let (qty_str, is_zero) = match line.picked_quantity {
        FinalizedQuantity::Grams(g) => (format!("{g} g"), g == 0),
        FinalizedQuantity::Pieces(1) => ("1 piece".to_owned(), false),
        FinalizedQuantity::Pieces(p) => (format!("{p} pieces"), p == 0),
    };
    let zero_note = if is_zero { " (not supplied)" } else { "" };
    format!(
        "{}: {} ({}){}",
        line.product_code,
        qty_str,
        format_money(line.final_amount_cents),
        zero_note
    )
}

/// NTF-R006 Compose shipment-dispatched letter (BR-NTF-001, BR-NTF-002).
pub fn on_shipment_dispatched(
    existing: Option<&Recipient>,
    order_number: &str,
    event_id: &str,
    carrier_id: &str,
    tracking_number: &str,
    occurred_at: DateTime<Utc>,
) -> (Recipient, Vec<NotificationLetter>) {
    let news = WaitingNews::ShipmentDispatched {
        event_id: event_id.to_owned(),
        carrier_id: carrier_id.to_owned(),
        tracking_number: tracking_number.to_owned(),
        occurred_at,
    };
    match existing {
        None => (
            Recipient {
                order_number: order_number.to_owned(),
                version: 1,
                standing: RecipientStanding::Unknown {
                    waiting: vec![news],
                },
            },
            Vec::new(),
        ),
        Some(Recipient {
            version,
            standing: RecipientStanding::Unknown { waiting },
            ..
        }) => {
            let mut next_waiting = waiting.clone();
            next_waiting.push(news);
            (
                Recipient {
                    order_number: order_number.to_owned(),
                    version: version + 1,
                    standing: RecipientStanding::Unknown {
                        waiting: next_waiting,
                    },
                },
                Vec::new(),
            )
        }
        Some(
            r @ Recipient {
                standing: RecipientStanding::Active { email_address, .. },
                ..
            },
        ) => (
            r.clone(),
            vec![make_dispatched_letter(
                order_number,
                event_id,
                email_address,
                carrier_id,
                tracking_number,
                occurred_at,
            )],
        ),
        Some(r) => (r.clone(), Vec::new()),
    }
}

/// NTF-R007 Compose shipment-delivered letter (BR-NTF-001, BR-NTF-002).
pub fn on_shipment_delivered(
    existing: Option<&Recipient>,
    order_number: &str,
    event_id: &str,
    delivered_at: DateTime<Utc>,
    occurred_at: DateTime<Utc>,
) -> (Recipient, Vec<NotificationLetter>) {
    let news = WaitingNews::ShipmentDelivered {
        event_id: event_id.to_owned(),
        delivered_at,
        occurred_at,
    };
    match existing {
        None => (
            Recipient {
                order_number: order_number.to_owned(),
                version: 1,
                standing: RecipientStanding::Unknown {
                    waiting: vec![news],
                },
            },
            Vec::new(),
        ),
        Some(Recipient {
            version,
            standing: RecipientStanding::Unknown { waiting },
            ..
        }) => {
            let mut next_waiting = waiting.clone();
            next_waiting.push(news);
            (
                Recipient {
                    order_number: order_number.to_owned(),
                    version: version + 1,
                    standing: RecipientStanding::Unknown {
                        waiting: next_waiting,
                    },
                },
                Vec::new(),
            )
        }
        Some(
            r @ Recipient {
                standing: RecipientStanding::Active { email_address, .. },
                ..
            },
        ) => (
            r.clone(),
            vec![make_delivered_letter(
                order_number,
                event_id,
                email_address,
                delivered_at,
                occurred_at,
            )],
        ),
        Some(r) => (r.clone(), Vec::new()),
    }
}

/// NTF-R008 Compose order-undelivered letter.
pub fn on_order_undelivered(
    existing: Option<&Recipient>,
    order_number: &str,
    event_id: &str,
    failure_reason: &str,
    refund_amount_cents: i64,
    occurred_at: DateTime<Utc>,
) -> (Option<Recipient>, Vec<NotificationLetter>) {
    match existing {
        Some(
            r @ Recipient {
                standing:
                    RecipientStanding::Active { email_address, .. }
                    | RecipientStanding::OfCancelledOrder { email_address, .. },
                ..
            },
        ) => (
            Some(r.clone()),
            vec![NotificationLetter {
                id: format!("letter-{order_number}-{event_id}"),
                order_number: order_number.to_owned(),
                kind: LetterKind::Undelivered,
                event_id: event_id.to_owned(),
                recipient: email_address.clone(),
                subject: format!("Order {order_number} undelivered"),
                body: format!(
                    "Reason: {failure_reason}; refund entitlement: {}",
                    format_money(refund_amount_cents)
                ),
                recorded_at: occurred_at,
            }],
        ),
        other => (other.cloned(), Vec::new()),
    }
}

/// NTF-R009 Compose payment-refunded letter (BR-NTF-001, BR-NTF-002: NEVER suppressed on cancelled orders).
pub fn on_payment_refunded(
    existing: Option<&Recipient>,
    order_number: &str,
    event_id: &str,
    amount_cents: i64,
    occurred_at: DateTime<Utc>,
) -> (Recipient, Vec<NotificationLetter>) {
    let news = WaitingNews::PaymentRefunded {
        event_id: event_id.to_owned(),
        amount_cents,
        occurred_at,
    };
    match existing {
        None => (
            Recipient {
                order_number: order_number.to_owned(),
                version: 1,
                standing: RecipientStanding::Unknown {
                    waiting: vec![news],
                },
            },
            Vec::new(),
        ),
        Some(Recipient {
            version,
            standing: RecipientStanding::Unknown { waiting },
            ..
        }) => {
            let mut next_waiting = waiting.clone();
            next_waiting.push(news);
            (
                Recipient {
                    order_number: order_number.to_owned(),
                    version: version + 1,
                    standing: RecipientStanding::Unknown {
                        waiting: next_waiting,
                    },
                },
                Vec::new(),
            )
        }
        Some(
            r @ Recipient {
                standing:
                    RecipientStanding::Active { email_address, .. }
                    | RecipientStanding::OfCancelledOrder { email_address, .. },
                ..
            },
        ) => (
            r.clone(),
            vec![make_refunded_letter(
                order_number,
                event_id,
                email_address,
                amount_cents,
                occurred_at,
            )],
        ),
    }
}

fn make_declined_letter(
    order_number: &str,
    event_id: &str,
    email: &str,
    order_cut_off: DateTime<Utc>,
    decline_reason: &str,
    occurred_at: DateTime<Utc>,
) -> NotificationLetter {
    let win = classify_window(order_cut_off, occurred_at);
    NotificationLetter {
        id: format!("letter-{order_number}-{event_id}"),
        order_number: order_number.to_owned(),
        kind: LetterKind::AttemptDeclined,
        event_id: event_id.to_owned(),
        recipient: email.to_owned(),
        subject: format!("Order {order_number} payment declined"),
        body: format!(
            "Decline reason: {decline_reason}; payment window is {}",
            window_phrase(win)
        ),
        recorded_at: occurred_at,
    }
}

fn make_dispatched_letter(
    order_number: &str,
    event_id: &str,
    email: &str,
    carrier_id: &str,
    tracking_number: &str,
    occurred_at: DateTime<Utc>,
) -> NotificationLetter {
    NotificationLetter {
        id: format!("letter-{order_number}-{event_id}"),
        order_number: order_number.to_owned(),
        kind: LetterKind::Dispatched,
        event_id: event_id.to_owned(),
        recipient: email.to_owned(),
        subject: format!("Order {order_number} dispatched"),
        body: format!("Carrier: {carrier_id}; tracking: {tracking_number}"),
        recorded_at: occurred_at,
    }
}

fn make_delivered_letter(
    order_number: &str,
    event_id: &str,
    email: &str,
    delivered_at: DateTime<Utc>,
    occurred_at: DateTime<Utc>,
) -> NotificationLetter {
    NotificationLetter {
        id: format!("letter-{order_number}-{event_id}"),
        order_number: order_number.to_owned(),
        kind: LetterKind::Delivered,
        event_id: event_id.to_owned(),
        recipient: email.to_owned(),
        subject: format!("Order {order_number} delivered"),
        body: format!("Delivered at {}", clock::format_in_tz(London, delivered_at)),
        recorded_at: occurred_at,
    }
}

fn make_refunded_letter(
    order_number: &str,
    event_id: &str,
    email: &str,
    amount_cents: i64,
    occurred_at: DateTime<Utc>,
) -> NotificationLetter {
    NotificationLetter {
        id: format!("letter-{order_number}-{event_id}"),
        order_number: order_number.to_owned(),
        kind: LetterKind::Refunded,
        event_id: event_id.to_owned(),
        recipient: email.to_owned(),
        subject: format!("Order {order_number} refunded"),
        body: format!("Refunded amount: {}", format_money(amount_cents)),
        recorded_at: occurred_at,
    }
}

fn format_money(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, (cents % 100).abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(s: &str) -> DateTime<Utc> {
        clock::parse_rfc3339_utc(s).unwrap()
    }

    #[test]
    fn shop_time_wording_waiting_news_flush_and_finalized_zero_lines() {
        let co_bst = ts("2026-07-15T19:00:00Z");
        let (u1, l0) = on_payment_declined(
            None,
            "O-1",
            "e1",
            "card expired",
            ts("2026-07-15T18:59:59Z"),
        );
        assert!(l0.is_empty());
        let (u2, _) = on_payment_refunded(Some(&u1), "O-1", "e2", 109, ts("2026-07-15T19:05:00Z"));
        let (active, flushed) = on_order_placed(
            Some(&u2),
            "O-1",
            "e0",
            "ada@example.com",
            2471,
            2491,
            co_bst,
            ts("2026-07-14T10:00:00Z"),
        );
        assert_eq!(flushed.len(), 3);
        assert!(flushed[0].body.contains("2026-07-15 20:00:00 BST"));
        assert!(
            flushed[1]
                .body
                .contains("open until 2026-07-15 20:00:00 BST")
        );
        assert_eq!(flushed[2].kind, LetterKind::Refunded);

        let (_, fin) = on_order_total_finalized(
            Some(&active),
            "O-1",
            "e3",
            &[
                FinalizedLineSummary {
                    product_code: "PEAR-CONF".to_owned(),
                    picked_quantity: FinalizedQuantity::Grams(540),
                    final_amount_cents: 109,
                },
                FinalizedLineSummary {
                    product_code: "APPL-GALA".to_owned(),
                    picked_quantity: FinalizedQuantity::Grams(0),
                    final_amount_cents: 0,
                },
            ],
            2379,
            ts("2026-07-16T07:40:00Z"),
        );
        assert!(fin[0].body.contains("540 g"));
        assert!(fin[0].body.contains("0 g (0.00) (not supplied)"));
    }
}

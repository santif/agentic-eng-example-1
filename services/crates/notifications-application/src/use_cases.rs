//! Notifications event reactions (NTF-R001..NTF-R009) and decoupled mail delivery runner.
//! @implements NTF-R001, NTF-R002, NTF-R003, NTF-R004, NTF-R005, NTF-R006, NTF-R007, NTF-R008, NTF-R009, FR-GEN-008, ADR-0007

use std::collections::BTreeSet;

use chrono::Duration;
use clock::Clock;
use mailkit::{EmailMessage, MailError, MailSender};
use notifications_domain::recipient;
use workflow::{CommitError, reaction};

use crate::ports::{IncomingEvent, NotificationsStore, NotificationsTx};

/// Mail delivery retry policy for `notifications-mailer`.
#[derive(Debug, Clone)]
pub struct MailerConfig {
    pub max_attempts: i32,
    pub base_backoff_seconds: i64,
    pub max_backoff_seconds: i64,
}

impl Default for MailerConfig {
    fn default() -> Self {
        Self {
            max_attempts: 5,
            base_backoff_seconds: 5,
            max_backoff_seconds: 300,
        }
    }
}

/// Application service for the Notifications bounded context.
pub struct NotificationsService<S, M, C> {
    store: S,
    mailer: M,
    clock: C,
    config: MailerConfig,
}

impl<S, M, C> NotificationsService<S, M, C>
where
    S: NotificationsStore,
    M: MailSender,
    C: Clock,
{
    pub fn new(store: S, mailer: M, clock: C, config: MailerConfig) -> Self {
        Self {
            store,
            mailer,
            clock,
            config,
        }
    }

    /// Handles an incoming event idempotently, updating recipient state and queuing letters atomically.
    pub async fn handle_event(&self, incoming: IncomingEvent) -> Result<(), CommitError> {
        let event_id = incoming.event_id().to_owned();
        reaction::once(3, || async {
            let now = self.clock.now();
            let mut tx = self.store.begin().await?;
            if tx.is_event_handled(&event_id).await? {
                tx.commit().await?;
                return Ok(());
            }

            let (updated_opt, prev_version, letters) = match &incoming {
                IncomingEvent::OrderPlaced {
                    event_id,
                    order_number,
                    customer_email,
                    estimated_total_cents,
                    maximum_total_cents,
                    order_cut_off,
                    occurred_at,
                } => {
                    let existing = tx.load_recipient(order_number).await?;
                    let prev_ver = existing.as_ref().map(|r| r.version);
                    let (updated, letters) = recipient::on_order_placed(
                        existing.as_ref(),
                        order_number,
                        event_id,
                        customer_email,
                        *estimated_total_cents,
                        *maximum_total_cents,
                        *order_cut_off,
                        *occurred_at,
                    );
                    (Some(updated), prev_ver, letters)
                }
                IncomingEvent::PaymentDeclined {
                    event_id,
                    order_number,
                    decline_reason,
                    occurred_at,
                } => {
                    let existing = tx.load_recipient(order_number).await?;
                    let prev_ver = existing.as_ref().map(|r| r.version);
                    let (updated, letters) = recipient::on_payment_declined(
                        existing.as_ref(),
                        order_number,
                        event_id,
                        decline_reason,
                        *occurred_at,
                    );
                    (Some(updated), prev_ver, letters)
                }
                IncomingEvent::OrderConfirmed {
                    event_id,
                    order_number,
                    occurred_at,
                } => {
                    let existing = tx.load_recipient(order_number).await?;
                    let prev_ver = existing.as_ref().map(|r| r.version);
                    let (updated_opt, letters) = recipient::on_order_confirmed(
                        existing.as_ref(),
                        order_number,
                        event_id,
                        *occurred_at,
                    );
                    (updated_opt, prev_ver, letters)
                }
                IncomingEvent::OrderCancelled {
                    event_id,
                    order_number,
                    cancellation_reason,
                    occurred_at,
                } => {
                    let existing = tx.load_recipient(order_number).await?;
                    let prev_ver = existing.as_ref().map(|r| r.version);
                    let (updated_opt, letters) = recipient::on_order_cancelled(
                        existing.as_ref(),
                        order_number,
                        event_id,
                        cancellation_reason,
                        *occurred_at,
                    );
                    (updated_opt, prev_ver, letters)
                }
                IncomingEvent::OrderTotalFinalized {
                    event_id,
                    order_number,
                    lines,
                    final_total_cents,
                    occurred_at,
                } => {
                    let existing = tx.load_recipient(order_number).await?;
                    let prev_ver = existing.as_ref().map(|r| r.version);
                    let (updated_opt, letters) = recipient::on_order_total_finalized(
                        existing.as_ref(),
                        order_number,
                        event_id,
                        lines,
                        *final_total_cents,
                        *occurred_at,
                    );
                    (updated_opt, prev_ver, letters)
                }
                IncomingEvent::ShipmentDispatched {
                    event_id,
                    order_number,
                    carrier_id,
                    tracking_number,
                    occurred_at,
                } => {
                    let existing = tx.load_recipient(order_number).await?;
                    let prev_ver = existing.as_ref().map(|r| r.version);
                    let (updated, letters) = recipient::on_shipment_dispatched(
                        existing.as_ref(),
                        order_number,
                        event_id,
                        carrier_id,
                        tracking_number,
                        *occurred_at,
                    );
                    (Some(updated), prev_ver, letters)
                }
                IncomingEvent::ShipmentDelivered {
                    event_id,
                    order_number,
                    delivered_at,
                    occurred_at,
                } => {
                    let existing = tx.load_recipient(order_number).await?;
                    let prev_ver = existing.as_ref().map(|r| r.version);
                    let (updated, letters) = recipient::on_shipment_delivered(
                        existing.as_ref(),
                        order_number,
                        event_id,
                        *delivered_at,
                        *occurred_at,
                    );
                    (Some(updated), prev_ver, letters)
                }
                IncomingEvent::OrderUndelivered {
                    event_id,
                    order_number,
                    failure_reason,
                    refund_amount_cents,
                    occurred_at,
                } => {
                    let existing = tx.load_recipient(order_number).await?;
                    let prev_ver = existing.as_ref().map(|r| r.version);
                    let (updated_opt, letters) = recipient::on_order_undelivered(
                        existing.as_ref(),
                        order_number,
                        event_id,
                        failure_reason,
                        refund_amount_cents.unwrap_or(0),
                        *occurred_at,
                    );
                    (updated_opt, prev_ver, letters)
                }
                IncomingEvent::PaymentRefunded {
                    event_id,
                    order_number,
                    amount_cents,
                    occurred_at,
                } => {
                    let existing = tx.load_recipient(order_number).await?;
                    let prev_ver = existing.as_ref().map(|r| r.version);
                    let (updated, letters) = recipient::on_payment_refunded(
                        existing.as_ref(),
                        order_number,
                        event_id,
                        *amount_cents,
                        *occurred_at,
                    );
                    (Some(updated), prev_ver, letters)
                }
            };

            if let Some(updated) = updated_opt {
                tx.upsert_recipient(&updated, prev_version).await?;
            }
            if !letters.is_empty() {
                tx.enqueue_letters(&letters, now).await?;
            }
            tx.mark_event_handled(&event_id, now).await?;
            tx.commit().await
        })
        .await
    }

    /// Drains pending emails in recording order (`notifications-mailer`).
    /// A transient failure or active backoff halts ONLY that order's subsequent emails.
    pub async fn drain_mail(&self) -> Result<usize, CommitError> {
        let pending = self.store.list_pending_emails().await?;
        let mut blocked_orders = BTreeSet::new();
        let mut sent_count = 0_usize;

        for email in pending {
            if blocked_orders.contains(&email.order_number) {
                continue;
            }
            let now = self.clock.now();
            if email.next_attempt_at > now {
                blocked_orders.insert(email.order_number.clone());
                continue;
            }

            let msg = EmailMessage {
                id: email.id.clone(),
                to: email.recipient.clone(),
                subject: email.subject.clone(),
                body: email.body.clone(),
            };
            let next_attempts = email.attempts + 1;
            match self.mailer.send(&msg).await {
                Ok(()) => {
                    self.store
                        .mark_email_delivered(email.position, next_attempts, now)
                        .await?;
                    sent_count += 1;
                }
                Err(MailError::Permanent(reason)) => {
                    self.store
                        .mark_email_given_up(
                            email.position,
                            next_attempts,
                            now,
                            &reason,
                            "permanent",
                        )
                        .await?;
                }
                Err(MailError::Transient(reason)) => {
                    if next_attempts >= self.config.max_attempts {
                        self.store
                            .mark_email_given_up(
                                email.position,
                                next_attempts,
                                now,
                                &reason,
                                "transient",
                            )
                            .await?;
                    } else {
                        let exp = (next_attempts - 1).clamp(0, 10) as u32;
                        let delay_secs = self
                            .config
                            .base_backoff_seconds
                            .saturating_mul(1_i64 << exp)
                            .min(self.config.max_backoff_seconds);
                        let next_at = now + Duration::seconds(delay_secs);
                        self.store
                            .mark_email_transient_failure(
                                email.position,
                                next_attempts,
                                next_at,
                                now,
                                &reason,
                            )
                            .await?;
                        blocked_orders.insert(email.order_number);
                    }
                }
            }
        }
        Ok(sent_count)
    }
}

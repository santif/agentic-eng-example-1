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

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet, VecDeque};
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use chrono::{DateTime, Utc};
    use clock::ManualClock;
    use notifications_domain::recipient::{NotificationLetter, Recipient};

    use super::*;
    use crate::ports::PendingEmail;

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct GivenUpRecord {
        id: String,
        attempts: i32,
        failure_kind: &'static str,
        reason: String,
    }

    #[derive(Default, Clone)]
    struct MemState {
        next_pos: i64,
        recipients: HashMap<String, Recipient>,
        handled: HashSet<String>,
        pending: Vec<PendingEmail>,
        delivered: Vec<String>,
        given_up: Vec<GivenUpRecord>,
    }

    #[derive(Clone, Default)]
    struct MemStore(Arc<Mutex<MemState>>);

    struct MemTx {
        store: MemStore,
        staged: MemState,
    }

    #[async_trait]
    impl NotificationsStore for MemStore {
        type Tx = MemTx;

        async fn begin(&self) -> Result<Self::Tx, CommitError> {
            Ok(MemTx {
                store: self.clone(),
                staged: self.0.lock().unwrap().clone(),
            })
        }

        async fn list_pending_emails(&self) -> Result<Vec<PendingEmail>, CommitError> {
            Ok(self.0.lock().unwrap().pending.clone())
        }

        async fn mark_email_delivered(
            &self,
            position: i64,
            _attempts: i32,
            _now: DateTime<Utc>,
        ) -> Result<(), CommitError> {
            let mut g = self.0.lock().unwrap();
            if let Some(idx) = g.pending.iter().position(|e| e.position == position) {
                let em = g.pending.remove(idx);
                g.delivered.push(em.id);
            }
            Ok(())
        }

        async fn mark_email_transient_failure(
            &self,
            position: i64,
            attempts: i32,
            next_attempt_at: DateTime<Utc>,
            _now: DateTime<Utc>,
            _reason: &str,
        ) -> Result<(), CommitError> {
            let mut g = self.0.lock().unwrap();
            if let Some(em) = g.pending.iter_mut().find(|e| e.position == position) {
                em.attempts = attempts;
                em.next_attempt_at = next_attempt_at;
            }
            Ok(())
        }

        async fn mark_email_given_up(
            &self,
            position: i64,
            attempts: i32,
            _now: DateTime<Utc>,
            reason: &str,
            failure_kind: &'static str,
        ) -> Result<(), CommitError> {
            let mut g = self.0.lock().unwrap();
            if let Some(idx) = g.pending.iter().position(|e| e.position == position) {
                let em = g.pending.remove(idx);
                g.given_up.push(GivenUpRecord {
                    id: em.id,
                    attempts,
                    failure_kind,
                    reason: reason.to_owned(),
                });
            }
            Ok(())
        }
    }

    #[async_trait]
    impl NotificationsTx for MemTx {
        async fn is_event_handled(&mut self, event_id: &str) -> Result<bool, CommitError> {
            Ok(self.staged.handled.contains(event_id))
        }

        async fn mark_event_handled(
            &mut self,
            event_id: &str,
            _handled_at: DateTime<Utc>,
        ) -> Result<(), CommitError> {
            self.staged.handled.insert(event_id.to_owned());
            Ok(())
        }

        async fn load_recipient(
            &mut self,
            order_number: &str,
        ) -> Result<Option<Recipient>, CommitError> {
            Ok(self.staged.recipients.get(order_number).cloned())
        }

        async fn upsert_recipient(
            &mut self,
            recipient: &Recipient,
            expected_version: Option<i32>,
        ) -> Result<(), CommitError> {
            if self
                .staged
                .recipients
                .get(&recipient.order_number)
                .map(|r| r.version)
                != expected_version
            {
                return Err(CommitError::Conflict);
            }
            self.staged
                .recipients
                .insert(recipient.order_number.clone(), recipient.clone());
            Ok(())
        }

        async fn enqueue_letters(
            &mut self,
            letters: &[NotificationLetter],
            recorded_at: DateTime<Utc>,
        ) -> Result<(), CommitError> {
            for l in letters {
                self.staged.next_pos += 1;
                self.staged.pending.push(PendingEmail {
                    position: self.staged.next_pos,
                    id: l.id.clone(),
                    order_number: l.order_number.clone(),
                    kind: l.kind.as_str().to_owned(),
                    recipient: l.recipient.clone(),
                    subject: l.subject.clone(),
                    body: l.body.clone(),
                    attempts: 0,
                    next_attempt_at: recorded_at,
                });
            }
            Ok(())
        }

        async fn commit(self) -> Result<(), CommitError> {
            *self.store.0.lock().unwrap() = self.staged;
            Ok(())
        }
    }

    type ScriptedMailMap = HashMap<String, VecDeque<Result<(), MailError>>>;

    #[derive(Clone, Default)]
    struct ScriptedMailer(Arc<Mutex<ScriptedMailMap>>);

    impl ScriptedMailer {
        fn script(&self, id: &str, outcomes: Vec<Result<(), MailError>>) {
            self.0
                .lock()
                .unwrap()
                .insert(id.to_owned(), outcomes.into_iter().collect());
        }
    }

    impl MailSender for ScriptedMailer {
        async fn send(&self, email: &EmailMessage) -> Result<(), MailError> {
            if let Some(q) = self.0.lock().unwrap().get_mut(&email.id)
                && let Some(step) = q.pop_front()
            {
                return step;
            }
            Ok(())
        }
    }

    fn seed_email(store: &MemStore, pos: i64, id: &str, order: &str, now: DateTime<Utc>) {
        store.0.lock().unwrap().pending.push(PendingEmail {
            position: pos,
            id: id.to_owned(),
            order_number: order.to_owned(),
            kind: "awaiting-payment".to_owned(),
            recipient: "ada@example.com".to_owned(),
            subject: id.to_owned(),
            body: id.to_owned(),
            attempts: 0,
            next_attempt_at: now,
        });
    }

    #[tokio::test]
    async fn drain_mail_holds_back_same_order_on_transient_error_respects_backoff_and_delivers_other_orders()
     {
        let t0 = clock::parse_rfc3339_utc("2026-03-02T10:15:00Z").unwrap();
        let clk = ManualClock::new(t0);
        let store = MemStore::default();
        let mailer = ScriptedMailer::default();

        seed_email(&store, 1, "O1-MAIL-1", "O-1001", t0);
        seed_email(&store, 2, "O1-MAIL-2", "O-1001", t0);
        seed_email(&store, 3, "O2-MAIL-1", "O-1002", t0);

        // O1-MAIL-1 fails transiently once, then succeeds
        mailer.script(
            "O1-MAIL-1",
            vec![
                Err(MailError::Transient("421 smtp busy".to_owned())),
                Ok(()),
            ],
        );

        let svc = NotificationsService::new(
            store.clone(),
            mailer,
            clk.clone(),
            MailerConfig {
                max_attempts: 3,
                base_backoff_seconds: 10,
                max_backoff_seconds: 60,
            },
        );

        // Pass 1 at t0: O1-MAIL-1 fails -> O1-MAIL-2 held back -> O2-MAIL-1 delivered!
        let sent1 = svc.drain_mail().await.unwrap();
        assert_eq!(sent1, 1);
        assert_eq!(store.0.lock().unwrap().delivered, vec!["O2-MAIL-1"]);
        assert_eq!(store.0.lock().unwrap().pending.len(), 2);

        // Pass 2 at t0 + 5s (before 10s backoff): neither O1-MAIL-1 nor O1-MAIL-2 may send!
        clk.advance_seconds(5);
        let sent2 = svc.drain_mail().await.unwrap();
        assert_eq!(sent2, 0);
        assert_eq!(store.0.lock().unwrap().delivered, vec!["O2-MAIL-1"]);

        // Pass 3 at t0 + 10s (backoff elapsed): O1-MAIL-1 and O1-MAIL-2 deliver in strict order!
        clk.advance_seconds(5);
        let sent3 = svc.drain_mail().await.unwrap();
        assert_eq!(sent3, 2);
        assert_eq!(
            store.0.lock().unwrap().delivered,
            vec!["O2-MAIL-1", "O1-MAIL-1", "O1-MAIL-2"]
        );
    }

    #[tokio::test]
    async fn drain_mail_gives_up_immediately_on_permanent_error_and_after_max_transient_attempts() {
        let t0 = clock::parse_rfc3339_utc("2026-03-02T10:15:00Z").unwrap();
        let clk = ManualClock::new(t0);
        let store = MemStore::default();
        let mailer = ScriptedMailer::default();

        seed_email(&store, 1, "PERM-1", "O-2001", t0);
        seed_email(&store, 2, "TRANS-EXHAUST", "O-2002", t0);

        mailer.script(
            "PERM-1",
            vec![Err(MailError::Permanent(
                "550 mailbox unavailable".to_owned(),
            ))],
        );
        mailer.script(
            "TRANS-EXHAUST",
            vec![
                Err(MailError::Transient("timeout 1".to_owned())),
                Err(MailError::Transient("timeout 2".to_owned())),
            ],
        );

        let svc = NotificationsService::new(
            store.clone(),
            mailer,
            clk.clone(),
            MailerConfig {
                max_attempts: 2,
                base_backoff_seconds: 5,
                max_backoff_seconds: 30,
            },
        );

        // Pass 1: PERM-1 immediately given up ("permanent", attempts=1); TRANS-EXHAUST retries at t0+5s
        assert_eq!(svc.drain_mail().await.unwrap(), 0);
        assert_eq!(
            store.0.lock().unwrap().given_up,
            vec![GivenUpRecord {
                id: "PERM-1".to_owned(),
                attempts: 1,
                failure_kind: "permanent",
                reason: "550 mailbox unavailable".to_owned(),
            }]
        );
        assert_eq!(store.0.lock().unwrap().pending.len(), 1);

        // Pass 2 after 5s backoff: TRANS-EXHAUST hits max_attempts=2 and is given up ("transient")
        clk.advance_seconds(5);
        assert_eq!(svc.drain_mail().await.unwrap(), 0);
        assert!(store.0.lock().unwrap().pending.is_empty());
        assert_eq!(
            store.0.lock().unwrap().given_up[1],
            GivenUpRecord {
                id: "TRANS-EXHAUST".to_owned(),
                attempts: 2,
                failure_kind: "transient",
                reason: "timeout 2".to_owned(),
            }
        );
    }
}

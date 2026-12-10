//! Project-agnostic mail delivery port with deterministic `Message-ID` and SMTP/log transports.

use std::future::Future;

use lettre::message::{Mailbox, MessageBuilder};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};
use thiserror::Error;

/// Outgoing email payload with stable identifier for deterministic `Message-ID`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailMessage {
    pub id: String,
    pub to: String,
    pub subject: String,
    pub body: String,
}

/// Mail delivery error distinguishing retryable transient outages from permanent rejections.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MailError {
    #[error("transient mail error: {0}")]
    Transient(String),
    #[error("permanent mail error: {0}")]
    Permanent(String),
}

/// Async mail sender port.
pub trait MailSender: Send + Sync {
    fn send(&self, email: &EmailMessage) -> impl Future<Output = Result<(), MailError>> + Send;
}

/// Builds a deterministic RFC 5322 `Message-ID` header value (`<id@domain>`).
pub fn deterministic_message_id(letter_id: &str, domain: &str) -> String {
    let clean_id: String = letter_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    format!("<{clean_id}@{domain}>")
}

/// Classifies an SMTP numeric status code into transient (`4xx`) or permanent (`5xx`).
pub fn classify_smtp_code(code: u16, detail: String) -> MailError {
    if (500..600).contains(&code) {
        MailError::Permanent(detail)
    } else {
        MailError::Transient(detail)
    }
}

/// SMTP transport configuration.
#[derive(Debug, Clone)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub from: String,
    pub message_id_domain: String,
    pub username: Option<String>,
    pub password: Option<String>,
    pub tls: bool,
}

/// Production/dev SMTP mail sender backed by `lettre`.
#[derive(Clone)]
pub struct SmtpMailSender {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
    message_id_domain: String,
}

impl SmtpMailSender {
    pub fn new(config: SmtpConfig) -> Result<Self, MailError> {
        let from: Mailbox = config
            .from
            .parse()
            .map_err(|e| MailError::Permanent(format!("invalid from address: {e}")))?;

        let mut builder = if config.tls {
            AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&config.host)
                .map_err(|e| MailError::Transient(e.to_string()))?
                .port(config.port)
        } else {
            AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&config.host).port(config.port)
        };

        if let (Some(u), Some(p)) = (config.username, config.password) {
            builder = builder.credentials(Credentials::new(u, p));
        }

        Ok(Self {
            transport: builder.build(),
            from,
            message_id_domain: config.message_id_domain,
        })
    }
}

impl MailSender for SmtpMailSender {
    async fn send(&self, email: &EmailMessage) -> Result<(), MailError> {
        let to: Mailbox = email
            .to
            .parse()
            .map_err(|e| MailError::Permanent(format!("invalid recipient mailbox: {e}")))?;
        let msg_id = deterministic_message_id(&email.id, &self.message_id_domain);
        let built = MessageBuilder::new()
            .from(self.from.clone())
            .to(to)
            .subject(&email.subject)
            .message_id(Some(msg_id))
            .body(email.body.clone())
            .map_err(|e| MailError::Permanent(format!("failed to build email: {e}")))?;

        self.transport.send(built).await.map(|_| ()).map_err(|err| {
            if err.is_permanent() {
                MailError::Permanent(err.to_string())
            } else {
                MailError::Transient(err.to_string())
            }
        })
    }
}

/// Structured log-only mail transport (`MAIL_TRANSPORT=log`).
#[derive(Debug, Clone, Default)]
pub struct LogMailSender {
    pub message_id_domain: String,
}

impl MailSender for LogMailSender {
    async fn send(&self, email: &EmailMessage) -> Result<(), MailError> {
        let msg_id = deterministic_message_id(&email.id, &self.message_id_domain);
        tracing::info!(
            message_id = %msg_id,
            to = %email.to,
            subject = %email.subject,
            "logged outgoing email"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_deterministic_message_id_and_classifies_smtp_codes() {
        assert_eq!(
            deterministic_message_id("letter-1001-evt-1", "example.test"),
            "<letter-1001-evt-1@example.test>"
        );
        assert_eq!(
            classify_smtp_code(450, "mailbox busy".to_owned()),
            MailError::Transient("mailbox busy".to_owned())
        );
        assert_eq!(
            classify_smtp_code(550, "no such user".to_owned()),
            MailError::Permanent("no such user".to_owned())
        );
    }
}

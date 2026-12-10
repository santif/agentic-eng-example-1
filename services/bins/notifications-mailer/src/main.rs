//! Notifications decoupled email delivery binary (`notifications-mailer`).
//! @implements NTF-R001, NTF-R002, NTF-R003, NTF-R004, NTF-R005, NTF-R006, NTF-R007, NTF-R008, NTF-R009, ADR-0007

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use mailkit::{EmailMessage, LogMailSender, MailError, MailSender, SmtpConfig, SmtpMailSender};
use notifications_application::use_cases::{MailerConfig, NotificationsService};
use notifications_infra::persistence::store::PgNotificationsStore;

const LOCK_NAME: &str = "notifications-mailer";

#[derive(Clone)]
enum SelectedMailer {
    Smtp(Box<SmtpMailSender>),
    Log(LogMailSender),
}

impl MailSender for SelectedMailer {
    async fn send(&self, email: &EmailMessage) -> Result<(), MailError> {
        match self {
            Self::Smtp(s) => s.send(email).await,
            Self::Log(l) => l.send(email).await,
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(code) = httpkit::maybe_run_healthcheck(8080).await {
        std::process::exit(code);
    }

    shop_runtime::init_tracing("notifications-mailer");
    let database_url = envcfg::required("DATABASE_URL")?;
    let max_conns: u32 = envcfg::parsed_or("DB_MAX_CONNECTIONS", 5)?;
    let bind_addr: SocketAddr = envcfg::string_or("BIND_ADDR", "0.0.0.0:8080").parse()?;
    let poll_ms: u64 = envcfg::parsed_or("MAILER_POLL_MS", 500)?;

    let config = MailerConfig {
        max_attempts: envcfg::parsed_or("MAILER_MAX_ATTEMPTS", 5)?,
        base_backoff_seconds: envcfg::parsed_or("MAILER_BASE_BACKOFF_SECONDS", 5)?,
        max_backoff_seconds: envcfg::parsed_or("MAILER_MAX_BACKOFF_SECONDS", 300)?,
    };

    let message_id_domain = envcfg::string_or("MAIL_MESSAGE_ID_DOMAIN", "theshop.example");
    let transport = envcfg::string_or("MAIL_TRANSPORT", "smtp");
    let mailer = match transport.trim().to_ascii_lowercase().as_str() {
        "log" => SelectedMailer::Log(LogMailSender { message_id_domain }),
        "smtp" => {
            let smtp_cfg = SmtpConfig {
                host: envcfg::required("SMTP_HOST")?,
                port: envcfg::parsed_or("SMTP_PORT", 1025)?,
                from: envcfg::string_or("MAIL_FROM", "orders@theshop.example"),
                message_id_domain,
                username: envcfg::optional("SMTP_USERNAME"),
                password: envcfg::optional_secret("SMTP_PASSWORD").map(|s| s.expose().to_owned()),
                tls: envcfg::bool_or("SMTP_TLS", false)?,
            };
            SelectedMailer::Smtp(Box::new(SmtpMailSender::new(smtp_cfg)?))
        }
        other => {
            return Err(
                format!("unsupported MAIL_TRANSPORT '{other}' (expected smtp or log)").into(),
            );
        }
    };

    let pool = pgkit::connect(&database_url, max_conns).await?;
    let clock = shop_runtime::build_clock(None).await?;
    let service = Arc::new(NotificationsService::new(
        PgNotificationsStore::new(pool.clone()),
        mailer,
        clock,
        config,
    ));

    let shutdown_rx = httpkit::install_shutdown_channel();
    let mailer_pool = pool.clone();
    let mailer_service = Arc::clone(&service);
    let mut mailer_shutdown = shutdown_rx.clone();
    let mailer_task = tokio::spawn(async move {
        loop {
            if *mailer_shutdown.borrow() {
                break;
            }
            let mut conn = match mailer_pool.acquire().await {
                Ok(c) => c,
                Err(err) => {
                    tracing::warn!(error = %err, "notifications-mailer failed to acquire lock connection");
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    continue;
                }
            };
            match pgkit::try_advisory_lock(&mut *conn, LOCK_NAME).await {
                Ok(true) => {
                    tracing::info!(lock = LOCK_NAME, "acquired notifications-mailer leadership");
                    loop {
                        if *mailer_shutdown.borrow() {
                            break;
                        }
                        match mailer_service.drain_mail().await {
                            Ok(n) if n > 0 => continue,
                            Ok(_) => {}
                            Err(err) => {
                                tracing::warn!(error = %err, "notifications-mailer pass failed");
                            }
                        }
                        tokio::select! {
                            _ = mailer_shutdown.changed() => break,
                            _ = tokio::time::sleep(Duration::from_millis(poll_ms)) => {}
                        }
                    }
                    let _ = pgkit::advisory_unlock(&mut *conn, LOCK_NAME).await;
                }
                Ok(false) => {
                    tokio::select! {
                        _ = mailer_shutdown.changed() => break,
                        _ = tokio::time::sleep(Duration::from_millis(500)) => {}
                    }
                }
                Err(err) => {
                    tracing::warn!(error = %err, "notifications-mailer advisory lock failed");
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
            }
        }
    });

    let app = httpkit::with_health_routes(Router::new(), shop_runtime::pg_readiness(pool));
    httpkit::serve_with_shutdown(bind_addr, app, Some(shutdown_rx)).await?;

    let _ = mailer_task.await;
    Ok(())
}

//! Project-agnostic PostgreSQL helpers: pools, advisory locks, bookkeeping tables
//! (`requests`, `handled_events`, `outbox`), and forward-only checksum-verified SQL migrations.

use std::time::Duration;

use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};
use sqlx::postgres::{PgPoolOptions, Postgres};
use sqlx::{Executor, FromRow, PgPool, Transaction};
use thiserror::Error;
use workflow::CommitError;

/// Typed storage error naming offending columns or schema drift rather than panicking.
#[derive(Debug, Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Sql(#[from] sqlx::Error),
    #[error("corrupt row field '{field}': {detail}")]
    CorruptRow { field: &'static str, detail: String },
    #[error("invalid schema identifier: {0}")]
    InvalidSchema(String),
}

/// Connects a PostgreSQL pool with bounded size and acquire timeout.
pub async fn connect(database_url: &str, max_connections: u32) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(Duration::from_secs(10))
        .connect(database_url)
        .await
}

/// Lightweight connectivity probe for `/readyz`.
pub async fn ping(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(pool)
        .await
        .map(|_| ())
}

/// Validates that a SQL schema name contains only lowercase ASCII letters, digits, or underscores.
pub fn validate_schema(schema: &str) -> Result<&str, StoreError> {
    if !schema.is_empty()
        && schema
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        Ok(schema)
    } else {
        Err(StoreError::InvalidSchema(schema.to_owned()))
    }
}

/// Classifies a `sqlx::Error` into `CommitError::Conflict` (unique/serialization/deadlock)
/// or `CommitError::Unavailable`.
pub fn classify_sqlx_error(err: &sqlx::Error) -> CommitError {
    if let sqlx::Error::Database(db_err) = err
        && let Some(code) = db_err.code()
        && matches!(code.as_ref(), "23505" | "40001" | "40P01")
    {
        // 23505 = unique_violation, 40001 = serialization_failure, 40P01 = deadlock_detected
        return CommitError::Conflict;
    }
    CommitError::Unavailable(err.to_string())
}

/// Returns `true` if the `sqlx::Error` is a PostgreSQL `unique_violation` (`23505`),
/// optionally matching a specific constraint name substring.
pub fn is_unique_violation(err: &sqlx::Error, constraint_substr: Option<&str>) -> bool {
    if let sqlx::Error::Database(db_err) = err
        && db_err.code().as_deref() == Some("23505")
    {
        return match constraint_substr {
            None => true,
            Some(needle) => db_err
                .constraint()
                .is_some_and(|name| name.contains(needle)),
        };
    }
    false
}

/// Computes a deterministic signed 64-bit PostgreSQL advisory lock key from a logical lock name.
pub fn advisory_lock_key(name: &str) -> i64 {
    let digest = Sha256::digest(name.as_bytes());
    let mut bytes = [0_u8; 8];
    bytes.copy_from_slice(&digest[..8]);
    i64::from_be_bytes(bytes)
}

/// Tries to acquire a session-level PostgreSQL advisory lock on a dedicated connection.
pub async fn try_advisory_lock<'a, E>(executor: E, lock_name: &str) -> Result<bool, sqlx::Error>
where
    E: Executor<'a, Database = Postgres>,
{
    let key = advisory_lock_key(lock_name);
    sqlx::query_scalar::<_, bool>("SELECT pg_try_advisory_lock($1)")
        .bind(key)
        .fetch_one(executor)
        .await
}

/// Releases a session-level PostgreSQL advisory lock on the same connection.
pub async fn advisory_unlock<'a, E>(executor: E, lock_name: &str) -> Result<bool, sqlx::Error>
where
    E: Executor<'a, Database = Postgres>,
{
    let key = advisory_lock_key(lock_name);
    sqlx::query_scalar::<_, bool>("SELECT pg_advisory_unlock($1)")
        .bind(key)
        .fetch_one(executor)
        .await
}

/// Recorded idempotence journal entry in `<schema>.requests`.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct RequestRecord {
    pub requester: String,
    pub identifier: String,
    pub kind: String,
    pub fingerprint: String,
    pub subject: String,
    pub outcome: String,
    pub reference: Option<String>,
    pub recorded_at: DateTime<Utc>,
}

/// Looks up `(requester, identifier)` in `<schema>.requests`.
pub async fn lookup_request(
    tx: &mut Transaction<'_, Postgres>,
    schema: &str,
    requester: &str,
    identifier: &str,
) -> Result<Option<RequestRecord>, StoreError> {
    let schema = validate_schema(schema)?;
    let sql = format!(
        "SELECT requester, identifier, kind, fingerprint, subject, outcome, reference, recorded_at \
         FROM {schema}.requests WHERE requester = $1 AND identifier = $2"
    );
    let rec = sqlx::query_as::<_, RequestRecord>(&sql)
        .bind(requester)
        .bind(identifier)
        .fetch_optional(&mut **tx)
        .await?;
    Ok(rec)
}

/// Inserts a new journal entry in `<schema>.requests`.
#[allow(clippy::too_many_arguments)]
pub async fn insert_request(
    tx: &mut Transaction<'_, Postgres>,
    schema: &str,
    requester: &str,
    identifier: &str,
    kind: &str,
    fingerprint: &str,
    subject: &str,
    outcome: &str,
    reference: Option<&str>,
    recorded_at: DateTime<Utc>,
) -> Result<(), StoreError> {
    let schema = validate_schema(schema)?;
    let sql = format!(
        "INSERT INTO {schema}.requests \
         (requester, identifier, kind, fingerprint, subject, outcome, reference, recorded_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"
    );
    sqlx::query(&sql)
        .bind(requester)
        .bind(identifier)
        .bind(kind)
        .bind(fingerprint)
        .bind(subject)
        .bind(outcome)
        .bind(reference)
        .bind(recorded_at)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Checks whether `event_id` has already been processed in `<schema>.handled_events`.
pub async fn is_event_handled(
    tx: &mut Transaction<'_, Postgres>,
    schema: &str,
    event_id: &str,
) -> Result<bool, StoreError> {
    let schema = validate_schema(schema)?;
    let sql = format!("SELECT EXISTS(SELECT 1 FROM {schema}.handled_events WHERE event_id = $1)");
    let exists = sqlx::query_scalar::<_, bool>(&sql)
        .bind(event_id)
        .fetch_one(&mut **tx)
        .await?;
    Ok(exists)
}

/// Records `event_id` as processed in `<schema>.handled_events`.
pub async fn mark_event_handled(
    tx: &mut Transaction<'_, Postgres>,
    schema: &str,
    event_id: &str,
    handled_at: DateTime<Utc>,
) -> Result<(), StoreError> {
    let schema = validate_schema(schema)?;
    let sql = format!(
        "INSERT INTO {schema}.handled_events (event_id, handled_at) VALUES ($1, $2) \
         ON CONFLICT (event_id) DO NOTHING"
    );
    sqlx::query(&sql)
        .bind(event_id)
        .bind(handled_at)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Row stored in `<schema>.outbox`.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct OutboxRow {
    pub position: i64,
    pub id: String,
    pub topic: String,
    pub key: String,
    pub payload: String,
    pub recorded_at: DateTime<Utc>,
    pub published_at: Option<DateTime<Utc>>,
}

/// Appends an outgoing wire message into `<schema>.outbox` inside the owning transaction.
pub async fn append_outbox(
    tx: &mut Transaction<'_, Postgres>,
    schema: &str,
    id: &str,
    topic: &str,
    key: &str,
    payload: &str,
    recorded_at: DateTime<Utc>,
) -> Result<(), StoreError> {
    let schema = validate_schema(schema)?;
    let sql = format!(
        "INSERT INTO {schema}.outbox (id, topic, key, payload, recorded_at) \
         VALUES ($1, $2, $3, $4, $5)"
    );
    sqlx::query(&sql)
        .bind(id)
        .bind(topic)
        .bind(key)
        .bind(payload)
        .bind(recorded_at)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Fetches up to `limit` unpublished outbox rows in strict ascending `position` order.
pub async fn fetch_unpublished_outbox(
    pool: &PgPool,
    schema: &str,
    limit: i64,
) -> Result<Vec<OutboxRow>, StoreError> {
    let schema = validate_schema(schema)?;
    let sql = format!(
        "SELECT position, id, topic, key, payload, recorded_at, published_at \
         FROM {schema}.outbox WHERE published_at IS NULL ORDER BY position ASC LIMIT $1"
    );
    let rows = sqlx::query_as::<_, OutboxRow>(&sql)
        .bind(limit)
        .fetch_all(pool)
        .await?;
    Ok(rows)
}

/// Marks a single outbox row published.
pub async fn mark_outbox_published(
    pool: &PgPool,
    schema: &str,
    position: i64,
    published_at: DateTime<Utc>,
) -> Result<(), StoreError> {
    let schema = validate_schema(schema)?;
    let sql = format!("UPDATE {schema}.outbox SET published_at = $1 WHERE position = $2");
    sqlx::query(&sql)
        .bind(published_at)
        .bind(position)
        .execute(pool)
        .await?;
    Ok(())
}

/// Returns the number of unpublished rows currently queued in `<schema>.outbox`.
pub async fn count_unpublished_outbox(pool: &PgPool, schema: &str) -> Result<i64, StoreError> {
    let schema = validate_schema(schema)?;
    let sql = format!("SELECT COUNT(*) FROM {schema}.outbox WHERE published_at IS NULL");
    let count = sqlx::query_scalar::<_, i64>(&sql).fetch_one(pool).await?;
    Ok(count)
}

/// Definition of a single forward-only SQL migration file.
#[derive(Debug, Clone, Copy)]
pub struct Migration {
    pub version: &'static str,
    pub sql: &'static str,
}

#[derive(Debug, Error)]
pub enum MigrationError {
    #[error("database error during migration: {0}")]
    Sql(#[from] sqlx::Error),
    #[error("migration checksum mismatch for {version}: applied={applied}, current={current}")]
    ChecksumMismatch {
        version: String,
        applied: String,
        current: String,
    },
}

/// Computes lowercase SHA-256 hex checksum of migration SQL text.
pub fn migration_checksum(sql: &str) -> String {
    let digest = Sha256::digest(sql.as_bytes());
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Applies forward-only SQL migrations under an exclusive PostgreSQL advisory lock,
/// recording each checksum in `public.schema_migrations` and failing on mutation of applied SQL.
pub async fn apply_migrations(
    pool: &PgPool,
    migrations: &[Migration],
) -> Result<usize, MigrationError> {
    let mut conn = pool.acquire().await?;
    let lock_key = advisory_lock_key("public.schema_migrations");
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(lock_key)
        .execute(&mut *conn)
        .await?;

    let result = apply_migrations_locked(&mut conn, migrations).await;

    let _ = sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(lock_key)
        .execute(&mut *conn)
        .await;

    result
}

async fn apply_migrations_locked(
    conn: &mut sqlx::pool::PoolConnection<Postgres>,
    migrations: &[Migration],
) -> Result<usize, MigrationError> {
    sqlx::raw_sql(
        "CREATE TABLE IF NOT EXISTS public.schema_migrations (\
            version TEXT PRIMARY KEY, \
            checksum TEXT NOT NULL, \
            applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW()\
         );",
    )
    .execute(&mut **conn)
    .await?;

    let mut applied_count = 0_usize;
    for mig in migrations {
        let checksum = migration_checksum(mig.sql);
        let existing = sqlx::query_scalar::<_, String>(
            "SELECT checksum FROM public.schema_migrations WHERE version = $1",
        )
        .bind(mig.version)
        .fetch_optional(&mut **conn)
        .await?;

        if let Some(prev) = existing {
            if prev != checksum {
                return Err(MigrationError::ChecksumMismatch {
                    version: mig.version.to_owned(),
                    applied: prev,
                    current: checksum,
                });
            }
            continue;
        }

        let mut tx = sqlx::Connection::begin(&mut **conn).await?;
        sqlx::raw_sql(mig.sql).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO public.schema_migrations (version, checksum) VALUES ($1, $2)")
            .bind(mig.version)
            .bind(&checksum)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        applied_count += 1;
    }

    Ok(applied_count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advisory_lock_keys_are_deterministic_and_distinct() {
        assert_eq!(
            advisory_lock_key("relay:alpha"),
            advisory_lock_key("relay:alpha")
        );
        assert_ne!(
            advisory_lock_key("relay:alpha"),
            advisory_lock_key("relay:beta")
        );
    }

    #[test]
    fn schema_validation_rejects_injection_characters() {
        assert!(validate_schema("alpha_1").is_ok());
        assert!(validate_schema("").is_err());
        assert!(validate_schema("alpha; DROP TABLE x").is_err());
        assert!(validate_schema("Alpha").is_err());
    }

    #[test]
    fn migration_checksum_is_64_hex_chars() {
        let c1 = migration_checksum("CREATE SCHEMA alpha;");
        let c2 = migration_checksum("CREATE SCHEMA beta;");
        assert_eq!(c1.len(), 64);
        assert_ne!(c1, c2);
    }
}

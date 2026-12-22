use duckdb::{params, Connection};
use serde::Serialize;
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
};

use crate::{
    validate_correlation_id, OperationReceipt, Outcome, ReceiptUpdateOutcome, TelemetryBatch,
    TraceContext,
};

pub fn open_store(
    path: impl AsRef<Path>,
) -> Result<Connection, Box<dyn std::error::Error + Send + Sync>> {
    let path = path.as_ref();
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)?;
    }
    let mut connection = Connection::open(path)?;
    let transaction = connection.transaction()?;
    transaction.execute_batch(
        "CREATE TABLE IF NOT EXISTS collector_schema_migrations (
            version INTEGER PRIMARY KEY,
            applied_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
        CREATE TABLE IF NOT EXISTS observations (
            schema_version UTINYINT NOT NULL,
            route_index UTINYINT NOT NULL CHECK (route_index <= 31),
            outcome VARCHAR NOT NULL,
            duration_ms UINTEGER NOT NULL CHECK (duration_ms <= 600000),
            status USMALLINT CHECK (status IS NULL OR (status >= 100 AND status <= 599)),
            ingested_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
        );",
    )?;
    let current_version: i64 = transaction.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM collector_schema_migrations",
        [],
        |row| row.get(0),
    )?;
    if current_version > 7 {
        return Err(format!(
            "database schema version {current_version} is newer than this collector supports"
        )
        .into());
    }
    if current_version < 1 {
        transaction.execute_batch(
            "CREATE TABLE IF NOT EXISTS batch_receipts (
                idempotency_key VARCHAR PRIMARY KEY,
                payload_sha256 VARCHAR NOT NULL,
                accepted_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
            );",
        )?;
        transaction.execute(
            "INSERT INTO collector_schema_migrations (version) VALUES (1)",
            [],
        )?;
    }
    if current_version < 2 {
        transaction.execute_batch(
            "CREATE TABLE observations_v2 (
                 schema_version UTINYINT NOT NULL,
                 route_index UTINYINT NOT NULL CHECK (route_index <= 31),
                 outcome VARCHAR NOT NULL,
                 duration_ms UINTEGER NOT NULL CHECK (duration_ms <= 600000),
                 status USMALLINT CHECK (status IS NULL OR (status >= 100 AND status <= 599)),
                 ingested_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
                 tenant_id VARCHAR NOT NULL
             );
             INSERT INTO observations_v2 (
                 schema_version, route_index, outcome, duration_ms, status, ingested_at, tenant_id
             )
                 SELECT schema_version, route_index, outcome, duration_ms, status, ingested_at, 'legacy'
                 FROM observations;
             DROP TABLE observations;
             ALTER TABLE observations_v2 RENAME TO observations;
             CREATE TABLE batch_receipts_v2 (
                 tenant_id VARCHAR NOT NULL,
                 idempotency_key VARCHAR NOT NULL,
                 payload_sha256 VARCHAR NOT NULL,
                 accepted_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
                 PRIMARY KEY (tenant_id, idempotency_key)
             );
             INSERT INTO batch_receipts_v2 (tenant_id, idempotency_key, payload_sha256, accepted_at)
                 SELECT 'legacy', idempotency_key, payload_sha256, accepted_at FROM batch_receipts;
             DROP TABLE batch_receipts;
             ALTER TABLE batch_receipts_v2 RENAME TO batch_receipts;",
        )?;
        transaction.execute(
            "INSERT INTO collector_schema_migrations (version) VALUES (2)",
            [],
        )?;
    }
    if current_version < 3 {
        transaction.execute_batch(
            "CREATE TABLE operation_receipt_revisions (
                tenant_id VARCHAR NOT NULL,
                operation_id VARCHAR NOT NULL,
                revision UBIGINT NOT NULL CHECK (revision >= 1),
                schema_version UTINYINT NOT NULL CHECK (schema_version = 1),
                producer_id VARCHAR NOT NULL,
                consumer_id VARCHAR NOT NULL,
                destination_ref VARCHAR NOT NULL,
                status VARCHAR NOT NULL CHECK (status IN ('queued', 'attempted', 'accepted', 'delivered', 'failed', 'expired')),
                created_at VARCHAR NOT NULL,
                updated_at VARCHAR NOT NULL,
                expires_at VARCHAR NOT NULL,
                attempt_count UBIGINT NOT NULL,
                retry_count UBIGINT NOT NULL CHECK (retry_count <= attempt_count),
                correlation_id VARCHAR,
                traceparent VARCHAR,
                failure_category VARCHAR,
                failure_code VARCHAR,
                receipt_json VARCHAR NOT NULL,
                recorded_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
                PRIMARY KEY (tenant_id, operation_id, revision),
                CHECK (
                    (status = 'failed' AND failure_category IS NOT NULL AND failure_code IS NOT NULL)
                    OR (status <> 'failed' AND failure_category IS NULL AND failure_code IS NULL)
                ),
                CHECK (status <> 'queued' OR (attempt_count = 0 AND retry_count = 0)),
                CHECK (status NOT IN ('attempted', 'accepted', 'delivered', 'failed') OR attempt_count >= 1)
            );
            CREATE INDEX operation_receipt_tenant_status_recorded
                ON operation_receipt_revisions (tenant_id, status, recorded_at);
            CREATE INDEX operation_receipt_tenant_recorded
                ON operation_receipt_revisions (tenant_id, recorded_at);",
        )?;
        transaction.execute(
            "INSERT INTO collector_schema_migrations (version) VALUES (3)",
            [],
        )?;
    }
    if current_version < 4 {
        transaction.execute_batch(
            "ALTER TABLE operation_receipt_revisions ADD COLUMN tracestate VARCHAR;",
        )?;
        transaction.execute(
            "INSERT INTO collector_schema_migrations (version) VALUES (4)",
            [],
        )?;
    }
    if current_version < 5 {
        transaction.execute_batch(
            "CREATE INDEX IF NOT EXISTS operation_receipt_tenant_correlation_updated
             ON operation_receipt_revisions (tenant_id, correlation_id, updated_at);",
        )?;
        transaction.execute(
            "INSERT INTO collector_schema_migrations (version) VALUES (5)",
            [],
        )?;
    }
    if current_version < 6 {
        transaction.execute_batch(
            "ALTER TABLE observations ADD COLUMN traceparent VARCHAR;
             ALTER TABLE observations ADD COLUMN tracestate VARCHAR;",
        )?;
        transaction.execute(
            "INSERT INTO collector_schema_migrations (version) VALUES (6)",
            [],
        )?;
    }
    if current_version < 7 {
        transaction.execute_batch(
            "ALTER TABLE observations ADD COLUMN correlation_id VARCHAR;
             CREATE INDEX IF NOT EXISTS observations_tenant_correlation_ingested
             ON observations (tenant_id, correlation_id, ingested_at);",
        )?;
        transaction.execute(
            "INSERT INTO collector_schema_migrations (version) VALUES (7)",
            [],
        )?;
    }
    transaction.commit()?;
    if current_version < 7 {
        // Persist catalog migrations before the collector begins accepting writes.
        // This keeps schema DDL out of the WAL that must be replayed after a crash.
        connection.execute_batch("CHECKPOINT;")?;
    }
    Ok(connection)
}

/// Commits a complete batch in one DuckDB transaction. The caller acknowledges
/// the HTTP request only after this function returns successfully.
fn validate_tenant_id(tenant_id: &str) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    if tenant_id.is_empty()
        || tenant_id.len() > 128
        || !tenant_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
    {
        return Err("tenant_id must be 1-128 ASCII letters, digits, '.', '_' or '-'".into());
    }
    Ok(())
}

pub fn persist_batch(
    connection: &mut Connection,
    batch: &TelemetryBatch,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    persist_batch_for_tenant(connection, "legacy", batch)
}

pub fn persist_batch_for_tenant(
    connection: &mut Connection,
    tenant_id: &str,
    batch: &TelemetryBatch,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    persist_batch_for_tenant_with_trace_context(connection, tenant_id, batch, None)
}

pub fn persist_batch_for_tenant_with_trace_context(
    connection: &mut Connection,
    tenant_id: &str,
    batch: &TelemetryBatch,
    trace_context: Option<&TraceContext>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    persist_batch_for_tenant_with_context(connection, tenant_id, batch, None, trace_context)
}

pub fn persist_batch_for_tenant_with_context(
    connection: &mut Connection,
    tenant_id: &str,
    batch: &TelemetryBatch,
    correlation_id: Option<&str>,
    trace_context: Option<&TraceContext>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    validate_tenant_id(tenant_id)?;
    if let Some(correlation_id) = correlation_id {
        validate_correlation_id(correlation_id)?;
    }
    if let Some(trace_context) = trace_context {
        trace_context.validate()?;
    }
    let transaction = connection.transaction()?;
    for event in &batch.events {
        let outcome = match event.outcome {
            Outcome::Success => "success",
            Outcome::NetworkError => "network_error",
            Outcome::HttpError => "http_error",
        };
        transaction.execute(
            "INSERT INTO observations (
                schema_version, route_index, outcome, duration_ms, status, tenant_id,
                correlation_id, traceparent, tracestate
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                event.schema_version,
                event.route_index,
                outcome,
                event.duration_ms,
                event.status,
                tenant_id,
                correlation_id,
                trace_context.map(|context| context.traceparent.as_str()),
                trace_context.and_then(|context| context.tracestate.as_deref())
            ],
        )?;
    }
    transaction.commit()?;
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersistOutcome {
    Inserted,
    Duplicate,
}

#[derive(Debug)]
pub struct IdempotencyConflict;

impl std::fmt::Display for IdempotencyConflict {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("idempotency key was already used with a different payload")
    }
}

impl std::error::Error for IdempotencyConflict {}

/// Persists a batch and its idempotency receipt in the same transaction.
/// Replaying the same key and payload is a successful no-op; reusing a key
/// with a different payload is rejected without changing stored observations.
pub fn persist_batch_idempotent(
    connection: &mut Connection,
    batch: &TelemetryBatch,
    idempotency: Option<(&str, &str)>,
) -> Result<PersistOutcome, Box<dyn std::error::Error + Send + Sync>> {
    persist_batch_idempotent_for_tenant(connection, "legacy", batch, idempotency)
}

pub fn persist_batch_idempotent_for_tenant(
    connection: &mut Connection,
    tenant_id: &str,
    batch: &TelemetryBatch,
    idempotency: Option<(&str, &str)>,
) -> Result<PersistOutcome, Box<dyn std::error::Error + Send + Sync>> {
    persist_batch_idempotent_with_trace_context_for_tenant(
        connection,
        tenant_id,
        batch,
        idempotency,
        None,
    )
}

pub fn persist_batch_idempotent_with_trace_context_for_tenant(
    connection: &mut Connection,
    tenant_id: &str,
    batch: &TelemetryBatch,
    idempotency: Option<(&str, &str)>,
    trace_context: Option<&TraceContext>,
) -> Result<PersistOutcome, Box<dyn std::error::Error + Send + Sync>> {
    persist_batch_idempotent_with_context_for_tenant(
        connection,
        tenant_id,
        batch,
        idempotency,
        None,
        trace_context,
    )
}

pub fn persist_batch_idempotent_with_context_for_tenant(
    connection: &mut Connection,
    tenant_id: &str,
    batch: &TelemetryBatch,
    idempotency: Option<(&str, &str)>,
    correlation_id: Option<&str>,
    trace_context: Option<&TraceContext>,
) -> Result<PersistOutcome, Box<dyn std::error::Error + Send + Sync>> {
    validate_tenant_id(tenant_id)?;
    if let Some(correlation_id) = correlation_id {
        validate_correlation_id(correlation_id)?;
    }
    if let Some(trace_context) = trace_context {
        trace_context.validate()?;
    }
    let transaction = connection.transaction()?;

    if let Some((key, payload_sha256)) = idempotency {
        let count: i64 = transaction.query_row(
            "SELECT COUNT(*) FROM batch_receipts WHERE tenant_id = ? AND idempotency_key = ?",
            params![tenant_id, key],
            |row| row.get(0),
        )?;
        if count > 0 {
            let existing: String = transaction.query_row(
                "SELECT payload_sha256 FROM batch_receipts WHERE tenant_id = ? AND idempotency_key = ?",
                params![tenant_id, key],
                |row| row.get(0),
            )?;
            if existing != payload_sha256 {
                return Err(Box::new(IdempotencyConflict));
            }
            return Ok(PersistOutcome::Duplicate);
        }
    }

    for event in &batch.events {
        let outcome = match event.outcome {
            Outcome::Success => "success",
            Outcome::NetworkError => "network_error",
            Outcome::HttpError => "http_error",
        };
        transaction.execute(
            "INSERT INTO observations (
                schema_version, route_index, outcome, duration_ms, status, tenant_id,
                correlation_id, traceparent, tracestate
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                event.schema_version,
                event.route_index,
                outcome,
                event.duration_ms,
                event.status,
                tenant_id,
                correlation_id,
                trace_context.map(|context| context.traceparent.as_str()),
                trace_context.and_then(|context| context.tracestate.as_deref())
            ],
        )?;
    }

    if let Some((key, payload_sha256)) = idempotency {
        transaction.execute(
            "INSERT INTO batch_receipts (tenant_id, idempotency_key, payload_sha256) VALUES (?, ?, ?)",
            params![tenant_id, key, payload_sha256],
        )?;
    }

    transaction.commit()?;
    Ok(PersistOutcome::Inserted)
}

fn insert_operation_receipt_revision(
    connection: &Connection,
    receipt: &OperationReceipt,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let receipt_json = serde_json::to_string(receipt)?;
    let failure_category = receipt
        .failure
        .as_ref()
        .map(|failure| failure.category.as_str());
    let failure_code = receipt
        .failure
        .as_ref()
        .map(|failure| failure.code.as_str());
    connection.execute(
        "INSERT INTO operation_receipt_revisions (
            tenant_id, operation_id, revision, schema_version, producer_id, consumer_id,
            destination_ref, status, created_at, updated_at, expires_at, attempt_count,
            retry_count, correlation_id, traceparent, tracestate, failure_category, failure_code, receipt_json
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            receipt.tenant_id.as_str(),
            receipt.operation_id.as_str(),
            receipt.revision,
            receipt.schema_version,
            receipt.producer_id.as_str(),
            receipt.consumer_id.as_str(),
            receipt.destination_ref.as_str(),
            receipt.status.as_str(),
            receipt.created_at.as_str(),
            receipt.updated_at.as_str(),
            receipt.expires_at.as_str(),
            receipt.attempt_count,
            receipt.retry_count,
            receipt.correlation_id.as_deref(),
            receipt.traceparent.as_deref(),
            receipt.tracestate.as_deref(),
            failure_category,
            failure_code,
            receipt_json
        ],
    )?;
    Ok(())
}

/// Appends a validated v1 receipt revision under the tenant resolved by
/// authentication. Older revisions are stale no-ops; exact duplicates are
/// idempotent; conflicting or skipped revisions are rejected.
pub fn append_operation_receipt(
    connection: &mut Connection,
    authenticated_tenant_id: &str,
    receipt: &OperationReceipt,
) -> Result<ReceiptUpdateOutcome, Box<dyn std::error::Error + Send + Sync>> {
    validate_tenant_id(authenticated_tenant_id)?;
    receipt.validate_for_tenant(authenticated_tenant_id)?;

    let transaction = connection.transaction()?;
    let count: i64 = transaction.query_row(
        "SELECT COUNT(*) FROM operation_receipt_revisions WHERE tenant_id = ? AND operation_id = ?",
        params![authenticated_tenant_id, receipt.operation_id.as_str()],
        |row| row.get(0),
    )?;

    let outcome = if count == 0 {
        receipt.validate_initial()?;
        ReceiptUpdateOutcome::Inserted
    } else {
        let latest_json: String = transaction.query_row(
            "SELECT receipt_json FROM operation_receipt_revisions
             WHERE tenant_id = ? AND operation_id = ?
             ORDER BY revision DESC LIMIT 1",
            params![authenticated_tenant_id, receipt.operation_id.as_str()],
            |row| row.get(0),
        )?;
        let current: OperationReceipt = serde_json::from_str(&latest_json)?;
        current.apply_update(receipt)?
    };

    if matches!(
        outcome,
        ReceiptUpdateOutcome::Duplicate | ReceiptUpdateOutcome::Stale
    ) {
        drop(transaction);
        return Ok(outcome);
    }

    match insert_operation_receipt_revision(&transaction, receipt) {
        Ok(()) => match transaction.commit() {
            Ok(()) => Ok(outcome),
            Err(commit_error) => {
                let existing = get_operation_receipt(
                    connection,
                    authenticated_tenant_id,
                    &receipt.operation_id,
                )?;
                match existing {
                    Some(current) if current == *receipt => Ok(ReceiptUpdateOutcome::Duplicate),
                    Some(current) => match current.apply_update(receipt) {
                        Ok(ReceiptUpdateOutcome::Duplicate) => Ok(ReceiptUpdateOutcome::Duplicate),
                        Ok(ReceiptUpdateOutcome::Stale) => Ok(ReceiptUpdateOutcome::Stale),
                        _ => Err(Box::new(commit_error)),
                    },
                    None => Err(Box::new(commit_error)),
                }
            }
        },
        Err(insert_error) => {
            drop(transaction);
            let existing =
                get_operation_receipt(connection, authenticated_tenant_id, &receipt.operation_id)?;
            match existing {
                Some(current) if current == *receipt => Ok(ReceiptUpdateOutcome::Duplicate),
                Some(current) => match current.apply_update(receipt) {
                    Ok(ReceiptUpdateOutcome::Duplicate) => Ok(ReceiptUpdateOutcome::Duplicate),
                    Ok(ReceiptUpdateOutcome::Stale) => Ok(ReceiptUpdateOutcome::Stale),
                    _ => Err(insert_error),
                },
                None => Err(insert_error),
            }
        }
    }
}

/// Returns only the latest receipt revision inside the authenticated tenant's
/// namespace. Operation IDs are never treated as authorization credentials.
pub fn get_operation_receipt(
    connection: &Connection,
    tenant_id: &str,
    operation_id: &str,
) -> Result<Option<OperationReceipt>, Box<dyn std::error::Error + Send + Sync>> {
    validate_tenant_id(tenant_id)?;
    if operation_id.is_empty() || operation_id.len() > 128 {
        return Ok(None);
    }
    let count: i64 = connection.query_row(
        "SELECT COUNT(*) FROM operation_receipt_revisions WHERE tenant_id = ? AND operation_id = ?",
        params![tenant_id, operation_id],
        |row| row.get(0),
    )?;
    if count == 0 {
        return Ok(None);
    }
    let receipt_json: String = connection.query_row(
        "SELECT receipt_json FROM operation_receipt_revisions
         WHERE tenant_id = ? AND operation_id = ?
         ORDER BY revision DESC LIMIT 1",
        params![tenant_id, operation_id],
        |row| row.get(0),
    )?;
    Ok(Some(serde_json::from_str(&receipt_json)?))
}

/// Returns the latest receipts for a tenant-scoped correlation ID.
/// The result is deliberately bounded to avoid turning correlation lookup into enumeration.
pub fn get_operation_receipts_by_correlation_id(
    connection: &Connection,
    tenant_id: &str,
    correlation_id: &str,
    limit: usize,
) -> Result<Vec<OperationReceipt>, Box<dyn std::error::Error + Send + Sync>> {
    validate_tenant_id(tenant_id)?;
    validate_correlation_id(correlation_id)?;
    if !(1..=50).contains(&limit) {
        return Err("limit must be between 1 and 50".into());
    }

    let mut statement = connection.prepare(
        "WITH latest AS (
            SELECT operation_id, MAX(revision) AS revision
            FROM operation_receipt_revisions
            WHERE tenant_id = ? AND correlation_id = ?
            GROUP BY operation_id
         )
         SELECT receipt.receipt_json
         FROM operation_receipt_revisions AS receipt
         JOIN latest
           ON latest.operation_id = receipt.operation_id
          AND latest.revision = receipt.revision
         WHERE receipt.tenant_id = ? AND receipt.correlation_id = ?
         ORDER BY TRY_CAST(receipt.updated_at AS TIMESTAMP) DESC, receipt.operation_id ASC
         LIMIT ?",
    )?;
    let rows = statement.query_map(
        params![
            tenant_id,
            correlation_id,
            tenant_id,
            correlation_id,
            limit as i64
        ],
        |row| row.get::<_, String>(0),
    )?;
    let mut receipts = Vec::new();
    for row in rows {
        receipts.push(serde_json::from_str(&row?)?);
    }
    Ok(receipts)
}

pub fn read_operation_receipts_by_correlation_id_from_path(
    path: impl AsRef<Path>,
    tenant_id: &str,
    correlation_id: &str,
    limit: usize,
) -> Result<Vec<OperationReceipt>, Box<dyn std::error::Error + Send + Sync>> {
    let connection = Connection::open(path)?;
    get_operation_receipts_by_correlation_id(&connection, tenant_id, correlation_id, limit)
}

/// Opens a short-lived connection for an HTTP read handler. The caller must
/// initialize/migrate the store before serving requests.
pub fn read_operation_receipt_from_path(
    path: impl AsRef<Path>,
    tenant_id: &str,
    operation_id: &str,
) -> Result<Option<OperationReceipt>, Box<dyn std::error::Error + Send + Sync>> {
    let connection = Connection::open(path)?;
    get_operation_receipt(&connection, tenant_id, operation_id)
}

/// Durable, tenant-scoped summary of the latest operation receipt state.
/// Historical revisions are reduced to one row per operation before aggregation.
pub const DEFAULT_STUCK_OPERATION_THRESHOLD_SECONDS: u64 = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OperationReceiptMetrics {
    pub operations_total: u64,
    pub operations_queued: u64,
    pub operations_attempted: u64,
    pub operations_accepted: u64,
    pub operations_delivered: u64,
    pub operations_failed: u64,
    pub operations_expired: u64,
    pub operation_retries_total: u64,
    pub oldest_active_operation_age_seconds: u64,
    pub oldest_queued_age_seconds: u64,
    pub worker_lag_seconds: u64,
    pub stuck_operations_total: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct OperationReceiptHistoryBucket {
    pub bucket_start: String,
    pub operations_created: u64,
    pub attempts: u64,
    pub operations_accepted: u64,
    pub operations_delivered: u64,
    pub operations_failed: u64,
    pub operations_expired: u64,
    pub retries_total: u64,
    pub average_queue_wait_seconds: Option<f64>,
    pub average_delivery_latency_seconds: Option<f64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct OperationFailureDistribution {
    pub category: String,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct OperationReceiptHistory {
    pub window: String,
    pub bucket: String,
    pub stuck_after_seconds: u64,
    pub series: Vec<OperationReceiptHistoryBucket>,
    pub failure_distribution: Vec<OperationFailureDistribution>,
    pub oldest_queued_age_seconds: u64,
    pub worker_lag_seconds: u64,
    pub stuck_operations_total: u64,
}

pub fn operation_receipt_metrics(
    connection: &Connection,
    tenant_id: &str,
) -> Result<OperationReceiptMetrics, Box<dyn std::error::Error + Send + Sync>> {
    operation_receipt_metrics_with_threshold(
        connection,
        tenant_id,
        DEFAULT_STUCK_OPERATION_THRESHOLD_SECONDS,
    )
}

fn operation_receipt_metrics_with_threshold(
    connection: &Connection,
    tenant_id: &str,
    stuck_after_seconds: u64,
) -> Result<OperationReceiptMetrics, Box<dyn std::error::Error + Send + Sync>> {
    validate_tenant_id(tenant_id)?;
    let row = connection.query_row(
        "WITH latest AS (
            SELECT operation_id, status, retry_count, created_at, updated_at,
                   ROW_NUMBER() OVER (PARTITION BY operation_id ORDER BY revision DESC) AS position
            FROM operation_receipt_revisions
            WHERE tenant_id = ?
         )
         SELECT
            COUNT(*),
            COUNT(*) FILTER (WHERE status = 'queued'),
            COUNT(*) FILTER (WHERE status = 'attempted'),
            COUNT(*) FILTER (WHERE status = 'accepted'),
            COUNT(*) FILTER (WHERE status = 'delivered'),
            COUNT(*) FILTER (WHERE status = 'failed'),
            COUNT(*) FILTER (WHERE status = 'expired'),
            COALESCE(SUM(retry_count), 0),
            COALESCE(MAX(CASE WHEN status IN ('queued', 'attempted', 'accepted')
                THEN GREATEST(date_diff('second', TRY_CAST(updated_at AS TIMESTAMP), CURRENT_TIMESTAMP), 0)
                ELSE NULL END), 0),
            COALESCE(MAX(CASE WHEN status = 'queued'
                THEN GREATEST(date_diff('second', TRY_CAST(created_at AS TIMESTAMP), CURRENT_TIMESTAMP), 0)
                ELSE NULL END), 0),
            COALESCE(MAX(CASE WHEN status IN ('attempted', 'accepted')
                THEN GREATEST(date_diff('second', TRY_CAST(updated_at AS TIMESTAMP), CURRENT_TIMESTAMP), 0)
                ELSE NULL END), 0),
            COUNT(*) FILTER (
                WHERE status IN ('queued', 'attempted', 'accepted')
                  AND GREATEST(date_diff('second', TRY_CAST(updated_at AS TIMESTAMP), CURRENT_TIMESTAMP), 0) >= ?
            )
         FROM latest WHERE position = 1",
        params![tenant_id, stuck_after_seconds as i64],
        |row| Ok(OperationReceiptMetrics {
            operations_total: row.get::<_, i64>(0)? as u64,
            operations_queued: row.get::<_, i64>(1)? as u64,
            operations_attempted: row.get::<_, i64>(2)? as u64,
            operations_accepted: row.get::<_, i64>(3)? as u64,
            operations_delivered: row.get::<_, i64>(4)? as u64,
            operations_failed: row.get::<_, i64>(5)? as u64,
            operations_expired: row.get::<_, i64>(6)? as u64,
            operation_retries_total: row.get::<_, i64>(7)? as u64,
            oldest_active_operation_age_seconds: row.get::<_, i64>(8)? as u64,
            oldest_queued_age_seconds: row.get::<_, i64>(9)? as u64,
            worker_lag_seconds: row.get::<_, i64>(10)? as u64,
            stuck_operations_total: row.get::<_, i64>(11)? as u64,
        }),
    )?;
    Ok(row)
}

pub fn operation_receipt_history(
    connection: &Connection,
    tenant_id: &str,
    window: &str,
    bucket: &str,
    stuck_after_seconds: u64,
) -> Result<OperationReceiptHistory, Box<dyn std::error::Error + Send + Sync>> {
    validate_tenant_id(tenant_id)?;
    let window_interval = match window {
        "24h" => "24 hours",
        "7d" => "7 days",
        "30d" => "30 days",
        _ => return Err("window must be 24h, 7d, or 30d".into()),
    };
    let bucket_unit = match bucket {
        "hour" => "hour",
        "day" => "day",
        _ => return Err("bucket must be hour or day".into()),
    };
    if !(30..=86_400).contains(&stuck_after_seconds) {
        return Err("stuck_after_seconds must be between 30 and 86400".into());
    }

    let sql = format!(
        "WITH revisions AS (
            SELECT operation_id, revision, status, created_at, updated_at,
                   attempt_count, retry_count, recorded_at,
                   COALESCE(LAG(retry_count) OVER (PARTITION BY operation_id ORDER BY revision), 0) AS previous_retry_count
            FROM operation_receipt_revisions
            WHERE tenant_id = ?
         ),
         windowed AS (
            SELECT * FROM revisions
            WHERE recorded_at >= CAST(CURRENT_TIMESTAMP AS TIMESTAMP) - INTERVAL '{window_interval}'
         )
         SELECT
            CAST(DATE_TRUNC('{bucket_unit}', recorded_at) AS VARCHAR),
            COUNT(*) FILTER (WHERE revision = 1),
            COUNT(*) FILTER (WHERE status = 'attempted'),
            COUNT(*) FILTER (WHERE status = 'accepted'),
            COUNT(*) FILTER (WHERE status = 'delivered'),
            COUNT(*) FILTER (WHERE status = 'failed'),
            COUNT(*) FILTER (WHERE status = 'expired'),
            COALESCE(SUM(CASE WHEN retry_count > previous_retry_count
                THEN retry_count - previous_retry_count ELSE 0 END), 0),
            AVG(CASE WHEN status = 'attempted' AND attempt_count = 1
                THEN GREATEST(date_diff('millisecond', TRY_CAST(created_at AS TIMESTAMP),
                    TRY_CAST(updated_at AS TIMESTAMP)), 0) / 1000.0 ELSE NULL END),
            AVG(CASE WHEN status = 'delivered'
                THEN GREATEST(date_diff('millisecond', TRY_CAST(created_at AS TIMESTAMP),
                    TRY_CAST(updated_at AS TIMESTAMP)), 0) / 1000.0 ELSE NULL END)
         FROM windowed
         GROUP BY 1
         ORDER BY 1"
    );
    let mut statement = connection.prepare(&sql)?;
    let rows = statement.query_map(params![tenant_id], |row| {
        Ok(OperationReceiptHistoryBucket {
            bucket_start: row.get(0)?,
            operations_created: row.get::<_, i64>(1)? as u64,
            attempts: row.get::<_, i64>(2)? as u64,
            operations_accepted: row.get::<_, i64>(3)? as u64,
            operations_delivered: row.get::<_, i64>(4)? as u64,
            operations_failed: row.get::<_, i64>(5)? as u64,
            operations_expired: row.get::<_, i64>(6)? as u64,
            retries_total: row.get::<_, i64>(7)? as u64,
            average_queue_wait_seconds: row.get(8)?,
            average_delivery_latency_seconds: row.get(9)?,
        })
    })?;
    let mut series = Vec::new();
    for row in rows {
        series.push(row?);
    }

    let failure_sql = format!(
        "SELECT failure_category, COUNT(*)
         FROM operation_receipt_revisions
         WHERE tenant_id = ? AND status = 'failed'
           AND recorded_at >= CAST(CURRENT_TIMESTAMP AS TIMESTAMP) - INTERVAL '{window_interval}'
         GROUP BY failure_category
         ORDER BY COUNT(*) DESC, failure_category ASC"
    );
    let mut failure_statement = connection.prepare(&failure_sql)?;
    let failure_rows = failure_statement.query_map(params![tenant_id], |row| {
        Ok(OperationFailureDistribution {
            category: row.get(0)?,
            total: row.get::<_, i64>(1)? as u64,
        })
    })?;
    let mut failure_distribution = Vec::new();
    for row in failure_rows {
        failure_distribution.push(row?);
    }

    let metrics =
        operation_receipt_metrics_with_threshold(connection, tenant_id, stuck_after_seconds)?;
    Ok(OperationReceiptHistory {
        window: window.to_owned(),
        bucket: bucket.to_owned(),
        stuck_after_seconds,
        series,
        failure_distribution,
        oldest_queued_age_seconds: metrics.oldest_queued_age_seconds,
        worker_lag_seconds: metrics.worker_lag_seconds,
        stuck_operations_total: metrics.stuck_operations_total,
    })
}

pub fn operation_receipt_history_from_path(
    path: impl AsRef<Path>,
    tenant_id: &str,
    window: &str,
    bucket: &str,
    stuck_after_seconds: u64,
) -> Result<OperationReceiptHistory, Box<dyn std::error::Error + Send + Sync>> {
    let connection = open_store(path)?;
    operation_receipt_history(&connection, tenant_id, window, bucket, stuck_after_seconds)
}

pub fn operation_receipt_metrics_from_path(
    path: impl AsRef<Path>,
    tenant_id: &str,
) -> Result<OperationReceiptMetrics, Box<dyn std::error::Error + Send + Sync>> {
    let connection = Connection::open(path)?;
    operation_receipt_metrics(&connection, tenant_id)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionSummary {
    pub observations_deleted: usize,
    pub receipts_deleted: usize,
    pub operation_receipt_revisions_deleted: usize,
}

/// Deletes observations and their idempotency receipts older than the same
/// retention window in one transaction. A zero-day or excessive window is rejected.
pub fn prune_retention(
    connection: &mut Connection,
    retention_days: u32,
) -> Result<RetentionSummary, Box<dyn std::error::Error + Send + Sync>> {
    prune_retention_for_tenant(connection, "legacy", retention_days)
}

pub fn prune_retention_for_tenant(
    connection: &mut Connection,
    tenant_id: &str,
    retention_days: u32,
) -> Result<RetentionSummary, Box<dyn std::error::Error + Send + Sync>> {
    validate_tenant_id(tenant_id)?;
    if !(1..=36_500).contains(&retention_days) {
        return Err("retention_days must be between 1 and 36500".into());
    }
    let interval = format!("INTERVAL '{retention_days} days'");
    let transaction = connection.transaction()?;
    let observations_deleted = transaction.execute(
        &format!("DELETE FROM observations WHERE tenant_id = ? AND ingested_at < CAST(CURRENT_TIMESTAMP AS TIMESTAMP) - {interval}"),
        params![tenant_id],
    )?;
    let receipts_deleted = transaction.execute(
        &format!("DELETE FROM batch_receipts WHERE tenant_id = ? AND accepted_at < CAST(CURRENT_TIMESTAMP AS TIMESTAMP) - {interval}"),
        params![tenant_id],
    )?;
    let operation_receipt_revisions_deleted = transaction.execute(
        &format!(
            "DELETE FROM operation_receipt_revisions
             WHERE tenant_id = ? AND operation_id IN (
                 SELECT operation_id FROM operation_receipt_revisions
                 WHERE tenant_id = ?
                 GROUP BY operation_id
                 HAVING MAX(recorded_at) < CAST(CURRENT_TIMESTAMP AS TIMESTAMP) - {interval}
             )"
        ),
        params![tenant_id, tenant_id],
    )?;
    transaction.commit()?;
    connection.execute_batch("CHECKPOINT;")?;
    Ok(RetentionSummary {
        observations_deleted,
        receipts_deleted,
        operation_receipt_revisions_deleted,
    })
}

/// Rebuilds a DuckDB database into a fresh sibling file to reclaim free pages.
///
/// The collector must be stopped and all other connections closed before this
/// offline operation. The original file is replaced only after the rebuilt
/// database has been detached and fsynced successfully.
pub fn compact_store(
    database_path: impl AsRef<Path>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let database_path = database_path.as_ref();
    if !database_path.is_file() {
        return Err(format!("database file does not exist: {}", database_path.display()).into());
    }
    let mut temporary_name = database_path.file_name().unwrap_or_default().to_os_string();
    temporary_name.push(".compact.tmp");
    let temporary_path = database_path.with_file_name(temporary_name);
    if temporary_path.exists() {
        fs::remove_file(&temporary_path)?;
    }

    let result = (|| {
        let connection = Connection::open(database_path)?;
        let source_catalog: String =
            connection.query_row("SELECT current_database()", [], |row| row.get(0))?;
        let source_identifier = source_catalog.replace('"', "\"\"");
        let escaped = temporary_path.to_string_lossy().replace('\'', "''");
        connection.execute_batch(&format!(
            "ATTACH '{escaped}' AS compacted (READ_WRITE);
             COPY FROM DATABASE \"{source_identifier}\" TO compacted;
             DETACH compacted;"
        ))?;
        drop(connection);
        File::open(&temporary_path)?.sync_all()?;
        fs::rename(&temporary_path, database_path)?;
        if let Some(parent) = database_path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            File::open(parent)?.sync_all()?;
        }
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    })();

    if result.is_err() && temporary_path.exists() {
        let _ = fs::remove_file(&temporary_path);
    }
    result
}

/// Writes a consistent Parquet snapshot to a sibling temporary file and then
/// atomically replaces the destination. DuckDB remains the recovery source of truth.
pub fn export_parquet(
    connection: &Connection,
    destination: impl AsRef<Path>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    export_parquet_for_tenant(connection, "legacy", destination)
}

pub fn export_parquet_for_tenant(
    connection: &Connection,
    tenant_id: &str,
    destination: impl AsRef<Path>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    validate_tenant_id(tenant_id)?;
    let destination = destination.as_ref();
    if let Some(parent) = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)?;
    }
    let temporary = temporary_path(destination);
    if temporary.exists() {
        fs::remove_file(&temporary)?;
    }

    let escaped = temporary.to_string_lossy().replace('\'', "''");
    let sql = format!(
        "COPY (SELECT tenant_id, schema_version, route_index, outcome, duration_ms, status, ingested_at, correlation_id, traceparent, tracestate FROM observations WHERE tenant_id = '{tenant_id}' ORDER BY ingested_at) TO '{escaped}' (FORMAT PARQUET, COMPRESSION ZSTD)"
    );
    connection.execute_batch(&sql)?;
    File::open(&temporary)?.sync_all()?;
    fs::rename(&temporary, destination)?;
    if let Some(parent) = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        File::open(parent)?.sync_all()?;
    }
    Ok(())
}

fn temporary_path(destination: &Path) -> PathBuf {
    let mut name = destination.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    destination.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        FailureCategory, Observation, OperationReceipt, Outcome, ReceiptFailure, ReceiptStatus,
        ReceiptUpdateOutcome,
    };
    use std::{
        env,
        process::Command,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn test_dir() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = env::temp_dir().join(format!("resilient-delivery-{nonce}"));
        fs::create_dir_all(&directory).expect("create isolated test directory");
        directory
    }

    fn sample_operation_receipt(tenant_id: &str, operation_id: &str) -> OperationReceipt {
        OperationReceipt {
            schema_version: 1,
            revision: 1,
            operation_id: operation_id.to_owned(),
            tenant_id: tenant_id.to_owned(),
            producer_id: "checkout".to_owned(),
            consumer_id: "orders".to_owned(),
            destination_ref: "orders-primary".to_owned(),
            status: ReceiptStatus::Queued,
            created_at: "2026-12-17T00:00:00Z".to_owned(),
            updated_at: "2026-12-17T00:00:00Z".to_owned(),
            expires_at: "2026-12-18T00:00:00Z".to_owned(),
            attempt_count: 0,
            retry_count: 0,
            correlation_id: Some("checkout-request-01".to_owned()),
            traceparent: Some("00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01".to_owned()),
            tracestate: Some("congo=t61rcWkgMzE,vendor=level-two-key".to_owned()),
            failure: None,
        }
    }

    fn sample_batch() -> TelemetryBatch {
        TelemetryBatch {
            schema_version: 1,
            events: vec![Observation {
                schema_version: 1,
                route_index: 2,
                outcome: Outcome::Success,
                duration_ms: 42,
                status: Some(200),
            }],
        }
    }

    #[test]
    fn migrates_legacy_database_without_losing_observations() {
        let directory = test_dir();
        let database = directory.join("legacy.duckdb");
        {
            let legacy = Connection::open(&database).unwrap();
            legacy
                .execute_batch(
                    "CREATE TABLE observations (
                    schema_version UTINYINT NOT NULL,
                    route_index UTINYINT NOT NULL CHECK (route_index <= 31),
                    outcome VARCHAR NOT NULL,
                    duration_ms UINTEGER NOT NULL CHECK (duration_ms <= 600000),
                    status USMALLINT CHECK (status IS NULL OR (status >= 100 AND status <= 599)),
                    ingested_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
                );
                INSERT INTO observations (schema_version, route_index, outcome, duration_ms, status)
                VALUES (1, 2, 'success', 17, 200);
                CREATE TABLE batch_receipts (
                    idempotency_key VARCHAR PRIMARY KEY,
                    payload_sha256 VARCHAR NOT NULL,
                    accepted_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
                );
                INSERT INTO batch_receipts (idempotency_key, payload_sha256)
                VALUES ('legacy-key', 'legacy-digest');
                CHECKPOINT;",
                )
                .unwrap();
        }

        let mut migrated = open_store(&database).unwrap();
        let version: i64 = migrated
            .query_row(
                "SELECT MAX(version) FROM collector_schema_migrations",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let observations: i64 = migrated
            .query_row("SELECT COUNT(*) FROM observations", [], |row| row.get(0))
            .unwrap();
        let receipts: i64 = migrated
            .query_row("SELECT COUNT(*) FROM batch_receipts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 7);
        assert_eq!(
            observations, 1,
            "legacy observations must survive migration"
        );
        assert_eq!(receipts, 1, "legacy receipt must survive migration");
        let operation_receipts: i64 = migrated
            .query_row(
                "SELECT COUNT(*) FROM operation_receipt_revisions",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            operation_receipts, 0,
            "v3 migration starts with no operation receipts"
        );
        let legacy_tenant: String = migrated
            .query_row(
                "SELECT tenant_id FROM batch_receipts WHERE idempotency_key = 'legacy-key'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(legacy_tenant, "legacy");

        assert_eq!(
            persist_batch_idempotent(
                &mut migrated,
                &sample_batch(),
                Some(("post-migration", "digest")),
            )
            .unwrap(),
            PersistOutcome::Inserted,
        );
        drop(migrated);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn committed_batches_survive_reopening_the_database() {
        let directory = test_dir();
        let database = directory.join("collector.duckdb");
        {
            let mut connection = open_store(&database).unwrap();
            persist_batch(&mut connection, &sample_batch()).unwrap();
        }
        {
            let connection = open_store(&database).unwrap();
            let count: i64 = connection
                .query_row("SELECT COUNT(*) FROM observations", [], |row| row.get(0))
                .unwrap();
            assert_eq!(count, 1);
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn idempotency_receipts_deduplicate_replays_and_reject_key_reuse() {
        let directory = test_dir();
        let database = directory.join("collector.duckdb");
        let mut connection = open_store(&database).unwrap();

        assert_eq!(
            persist_batch_idempotent(
                &mut connection,
                &sample_batch(),
                Some(("batch-1", "digest-a"))
            )
            .unwrap(),
            PersistOutcome::Inserted
        );
        assert_eq!(
            persist_batch_idempotent(
                &mut connection,
                &sample_batch(),
                Some(("batch-1", "digest-a"))
            )
            .unwrap(),
            PersistOutcome::Duplicate
        );
        assert!(persist_batch_idempotent(
            &mut connection,
            &sample_batch(),
            Some(("batch-1", "digest-b"))
        )
        .is_err());

        let count: i64 = connection
            .query_row("SELECT COUNT(*) FROM observations", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
        let receipts: i64 = connection
            .query_row("SELECT COUNT(*) FROM batch_receipts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(receipts, 1);
        drop(connection);

        // Simulate a committed transaction whose HTTP acknowledgement was lost
        // during a process crash: reopening must preserve the dedupe receipt.
        let mut recovered = open_store(&database).unwrap();
        assert_eq!(
            persist_batch_idempotent(
                &mut recovered,
                &sample_batch(),
                Some(("batch-1", "digest-a"))
            )
            .unwrap(),
            PersistOutcome::Duplicate
        );
        let recovered_count: i64 = recovered
            .query_row("SELECT COUNT(*) FROM observations", [], |row| row.get(0))
            .unwrap();
        assert_eq!(recovered_count, 1);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn retention_prunes_old_observations_and_idempotency_receipts_together() {
        let directory = test_dir();
        let database = directory.join("collector.duckdb");
        let mut connection = open_store(&database).unwrap();
        persist_batch_idempotent(
            &mut connection,
            &sample_batch(),
            Some(("old-batch", "digest")),
        )
        .unwrap();
        connection
            .execute_batch(
                "UPDATE observations SET ingested_at = CAST(CURRENT_TIMESTAMP AS TIMESTAMP) - INTERVAL '10 days';
             UPDATE batch_receipts SET accepted_at = CAST(CURRENT_TIMESTAMP AS TIMESTAMP) - INTERVAL '10 days';",
            )
            .unwrap();

        let result = prune_retention(&mut connection, 7).unwrap();
        assert_eq!(result.observations_deleted, 1);
        assert_eq!(result.receipts_deleted, 1);
        let observations: i64 = connection
            .query_row("SELECT COUNT(*) FROM observations", [], |row| row.get(0))
            .unwrap();
        let receipts: i64 = connection
            .query_row("SELECT COUNT(*) FROM batch_receipts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(observations, 0);
        assert_eq!(receipts, 0);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn retention_rejects_invalid_windows() {
        let directory = test_dir();
        let database = directory.join("collector.duckdb");
        let mut connection = open_store(&database).unwrap();
        assert!(prune_retention(&mut connection, 0).is_err());
        assert!(prune_retention(&mut connection, 36_501).is_err());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn offline_compaction_preserves_committed_observations_and_receipts() {
        let directory = test_dir();
        let database = directory.join("collector.duckdb");
        {
            let mut connection = open_store(&database).unwrap();
            persist_batch_idempotent(
                &mut connection,
                &sample_batch(),
                Some(("compact-batch", "digest")),
            )
            .unwrap();
            for _ in 0..20 {
                persist_batch(&mut connection, &sample_batch()).unwrap();
            }
            connection
                .execute("DELETE FROM observations WHERE ingested_at < CAST(CURRENT_TIMESTAMP AS TIMESTAMP) + INTERVAL '1 second'", [])
                .unwrap();
            // Reinsert one committed record after the deletion to validate the rebuilt store.
            persist_batch_idempotent(
                &mut connection,
                &sample_batch(),
                Some(("compact-batch-2", "digest-2")),
            )
            .unwrap();
        }

        compact_store(&database).unwrap();

        let recovered = open_store(&database).unwrap();
        let observations: i64 = recovered
            .query_row("SELECT COUNT(*) FROM observations", [], |row| row.get(0))
            .unwrap();
        let receipts: i64 = recovered
            .query_row("SELECT COUNT(*) FROM batch_receipts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(observations, 1);
        assert_eq!(receipts, 2);
        drop(recovered);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn exports_a_readable_parquet_snapshot() {
        let directory = test_dir();
        let database = directory.join("collector.duckdb");
        let parquet = directory.join("snapshots/telemetry.parquet");
        let mut connection = open_store(&database).unwrap();
        persist_batch(&mut connection, &sample_batch()).unwrap();
        export_parquet(&connection, &parquet).unwrap();

        assert!(parquet.metadata().unwrap().len() > 0);
        let parquet_sql_path = parquet.to_string_lossy().replace('\'', "''");
        let count: i64 = connection
            .query_row(
                &format!("SELECT COUNT(*) FROM read_parquet('{parquet_sql_path}')"),
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn tenant_scoped_receipts_and_observations_are_isolated() {
        let directory = test_dir();
        let database = directory.join("collector.duckdb");
        let mut connection = open_store(&database).unwrap();

        assert_eq!(
            persist_batch_idempotent_for_tenant(
                &mut connection,
                "tenant-a",
                &sample_batch(),
                Some(("shared-key", "digest-a")),
            )
            .unwrap(),
            PersistOutcome::Inserted
        );
        assert_eq!(
            persist_batch_idempotent_for_tenant(
                &mut connection,
                "tenant-b",
                &sample_batch(),
                Some(("shared-key", "digest-a")),
            )
            .unwrap(),
            PersistOutcome::Inserted
        );
        assert_eq!(
            persist_batch_idempotent_for_tenant(
                &mut connection,
                "tenant-a",
                &sample_batch(),
                Some(("shared-key", "digest-a")),
            )
            .unwrap(),
            PersistOutcome::Duplicate
        );
        assert!(persist_batch_idempotent_for_tenant(
            &mut connection,
            "tenant-a",
            &sample_batch(),
            Some(("shared-key", "different-digest")),
        )
        .is_err());

        let tenant_a_rows: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM observations WHERE tenant_id = 'tenant-a'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let tenant_b_rows: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM observations WHERE tenant_id = 'tenant-b'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let receipt_count: i64 = connection
            .query_row("SELECT COUNT(*) FROM batch_receipts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(tenant_a_rows, 1);
        assert_eq!(tenant_b_rows, 1);
        assert_eq!(receipt_count, 2);

        drop(connection);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn retention_and_parquet_exports_are_tenant_scoped() {
        let directory = test_dir();
        let database = directory.join("collector.duckdb");
        let tenant_a_export = directory.join("tenant-a.parquet");
        let tenant_b_export = directory.join("tenant-b.parquet");
        let mut connection = open_store(&database).unwrap();
        assert_eq!(
            persist_batch_idempotent_for_tenant(
                &mut connection,
                "tenant-a",
                &sample_batch(),
                Some(("tenant-a-key", "digest-a")),
            )
            .unwrap(),
            PersistOutcome::Inserted
        );
        assert_eq!(
            persist_batch_idempotent_for_tenant(
                &mut connection,
                "tenant-b",
                &sample_batch(),
                Some(("tenant-b-key", "digest-b")),
            )
            .unwrap(),
            PersistOutcome::Inserted
        );
        connection.execute(
            "UPDATE observations SET ingested_at = CAST(CURRENT_TIMESTAMP AS TIMESTAMP) - INTERVAL '10 days' WHERE tenant_id = 'tenant-a'",
            [],
        ).unwrap();
        connection.execute(
            "UPDATE batch_receipts SET accepted_at = CAST(CURRENT_TIMESTAMP AS TIMESTAMP) - INTERVAL '10 days' WHERE tenant_id = 'tenant-a'",
            [],
        ).unwrap();

        let pruned = prune_retention_for_tenant(&mut connection, "tenant-a", 7).unwrap();
        assert_eq!(pruned.observations_deleted, 1);
        let tenant_b_rows: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM observations WHERE tenant_id = 'tenant-b'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tenant_b_rows, 1);

        let tenant_a_receipts: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM batch_receipts WHERE tenant_id = 'tenant-a'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let tenant_b_receipts: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM batch_receipts WHERE tenant_id = 'tenant-b'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tenant_a_receipts, 0);
        assert_eq!(tenant_b_receipts, 1);

        export_parquet_for_tenant(&connection, "tenant-a", &tenant_a_export).unwrap();
        export_parquet_for_tenant(&connection, "tenant-b", &tenant_b_export).unwrap();
        let tenant_a_path = tenant_a_export.to_string_lossy().replace('\'', "''");
        let tenant_b_path = tenant_b_export.to_string_lossy().replace('\'', "''");
        let tenant_a_export_rows: i64 = connection
            .query_row(
                &format!("SELECT COUNT(*) FROM read_parquet('{tenant_a_path}')"),
                [],
                |row| row.get(0),
            )
            .unwrap();
        let tenant_b_export_rows: i64 = connection
            .query_row(
                &format!("SELECT COUNT(*) FROM read_parquet('{tenant_b_path}')"),
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tenant_a_export_rows, 0);
        assert_eq!(tenant_b_export_rows, 1);
        drop(connection);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn invalid_row_rolls_back_the_entire_batch() {
        let directory = test_dir();
        let database = directory.join("collector.duckdb");
        let mut connection = open_store(&database).unwrap();
        let mut batch = sample_batch();
        batch.events.push(Observation {
            schema_version: 1,
            route_index: 255,
            outcome: Outcome::NetworkError,
            duration_ms: 1,
            status: None,
        });
        assert!(persist_batch(&mut connection, &batch).is_err());
        let count: i64 = connection
            .query_row("SELECT COUNT(*) FROM observations", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);
        fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn operation_receipts_are_revisioned_idempotent_and_tenant_scoped() {
        let directory = test_dir();
        let database = directory.join("operation-receipts.duckdb");
        let mut connection = open_store(&database).unwrap();

        let tenant_a_v1 = sample_operation_receipt("tenant-a", "same-operation");
        let tenant_b_v1 = sample_operation_receipt("tenant-b", "same-operation");
        assert_eq!(
            append_operation_receipt(&mut connection, "tenant-a", &tenant_a_v1).unwrap(),
            ReceiptUpdateOutcome::Inserted
        );
        assert_eq!(
            append_operation_receipt(&mut connection, "tenant-a", &tenant_a_v1).unwrap(),
            ReceiptUpdateOutcome::Duplicate
        );
        assert_eq!(
            append_operation_receipt(&mut connection, "tenant-b", &tenant_b_v1).unwrap(),
            ReceiptUpdateOutcome::Inserted
        );

        let mut tenant_a_v2 = tenant_a_v1.clone();
        tenant_a_v2.revision = 2;
        tenant_a_v2.status = ReceiptStatus::Attempted;
        tenant_a_v2.attempt_count = 1;
        tenant_a_v2.updated_at = "2026-12-17T00:00:01Z".to_owned();
        assert_eq!(
            append_operation_receipt(&mut connection, "tenant-a", &tenant_a_v2).unwrap(),
            ReceiptUpdateOutcome::Updated
        );
        assert_eq!(
            append_operation_receipt(&mut connection, "tenant-a", &tenant_a_v2).unwrap(),
            ReceiptUpdateOutcome::Duplicate
        );
        assert_eq!(
            append_operation_receipt(&mut connection, "tenant-a", &tenant_a_v1).unwrap(),
            ReceiptUpdateOutcome::Stale
        );

        let mut conflicting = tenant_a_v2.clone();
        conflicting.destination_ref = "orders-secondary".to_owned();
        assert!(append_operation_receipt(&mut connection, "tenant-a", &conflicting).is_err());

        let mut skipped = tenant_a_v2.clone();
        skipped.revision = 4;
        skipped.status = ReceiptStatus::Accepted;
        skipped.updated_at = "2026-12-17T00:00:02Z".to_owned();
        assert!(append_operation_receipt(&mut connection, "tenant-a", &skipped).is_err());

        let mut tenant_a_v3 = tenant_a_v2.clone();
        tenant_a_v3.revision = 3;
        tenant_a_v3.status = ReceiptStatus::Accepted;
        tenant_a_v3.updated_at = "2026-12-17T00:00:02Z".to_owned();
        assert_eq!(
            append_operation_receipt(&mut connection, "tenant-a", &tenant_a_v3).unwrap(),
            ReceiptUpdateOutcome::Updated
        );
        let mut tenant_a_v4 = tenant_a_v3.clone();
        tenant_a_v4.revision = 4;
        tenant_a_v4.status = ReceiptStatus::Delivered;
        tenant_a_v4.updated_at = "2026-12-17T00:00:03Z".to_owned();
        assert_eq!(
            append_operation_receipt(&mut connection, "tenant-a", &tenant_a_v4).unwrap(),
            ReceiptUpdateOutcome::Updated
        );
        let mut terminal_update = tenant_a_v4.clone();
        terminal_update.revision = 5;
        terminal_update.status = ReceiptStatus::Attempted;
        terminal_update.attempt_count = 2;
        terminal_update.retry_count = 1;
        terminal_update.updated_at = "2026-12-17T00:00:04Z".to_owned();
        assert!(append_operation_receipt(&mut connection, "tenant-a", &terminal_update).is_err());

        assert!(append_operation_receipt(&mut connection, "tenant-b", &tenant_a_v1).is_err());
        assert_eq!(
            get_operation_receipt(&connection, "tenant-a", "same-operation")
                .unwrap()
                .unwrap(),
            tenant_a_v4
        );
        assert_eq!(
            get_operation_receipt(&connection, "tenant-b", "same-operation")
                .unwrap()
                .unwrap(),
            tenant_b_v1
        );
        let stored_tracestate: Option<String> = connection
            .query_row(
                "SELECT tracestate FROM operation_receipt_revisions WHERE tenant_id = ? AND operation_id = ? AND revision = 4",
                params!["tenant-a", "same-operation"],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            stored_tracestate.as_deref(),
            Some("congo=t61rcWkgMzE,vendor=level-two-key")
        );
        assert!(get_operation_receipt(&connection, "tenant-b", "only-in-a")
            .unwrap()
            .is_none());

        drop(connection);
        let reopened = open_store(&database).unwrap();
        assert_eq!(
            get_operation_receipt(&reopened, "tenant-a", "same-operation")
                .unwrap()
                .unwrap(),
            tenant_a_v4
        );
        drop(reopened);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn operation_receipt_retention_prunes_complete_history_for_only_one_tenant() {
        let directory = test_dir();
        let database = directory.join("operation-retention.duckdb");
        let mut connection = open_store(&database).unwrap();

        let tenant_a_v1 = sample_operation_receipt("tenant-a", "old-operation");
        append_operation_receipt(&mut connection, "tenant-a", &tenant_a_v1).unwrap();
        let mut tenant_a_v2 = tenant_a_v1.clone();
        tenant_a_v2.revision = 2;
        tenant_a_v2.status = ReceiptStatus::Attempted;
        tenant_a_v2.attempt_count = 1;
        tenant_a_v2.updated_at = "2026-12-17T00:00:01Z".to_owned();
        append_operation_receipt(&mut connection, "tenant-a", &tenant_a_v2).unwrap();

        let tenant_b = sample_operation_receipt("tenant-b", "fresh-operation");
        append_operation_receipt(&mut connection, "tenant-b", &tenant_b).unwrap();
        connection
            .execute(
                "UPDATE operation_receipt_revisions
                 SET recorded_at = CAST(CURRENT_TIMESTAMP AS TIMESTAMP) - INTERVAL '10 days'
                 WHERE tenant_id = 'tenant-a'",
                [],
            )
            .unwrap();

        let summary = prune_retention_for_tenant(&mut connection, "tenant-a", 7).unwrap();
        assert_eq!(summary.operation_receipt_revisions_deleted, 2);
        assert!(
            get_operation_receipt(&connection, "tenant-a", "old-operation")
                .unwrap()
                .is_none()
        );
        assert_eq!(
            get_operation_receipt(&connection, "tenant-b", "fresh-operation")
                .unwrap()
                .unwrap(),
            tenant_b
        );
        drop(connection);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn schema_v3_migration_rolls_back_when_receipt_index_creation_fails() {
        let directory = test_dir();
        let database = directory.join("v2-migration-failure.duckdb");
        {
            let legacy = Connection::open(&database).unwrap();
            legacy
                .execute_batch(
                    "CREATE TABLE collector_schema_migrations (
                        version INTEGER PRIMARY KEY,
                        applied_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
                    );
                    INSERT INTO collector_schema_migrations (version) VALUES (1), (2);
                    CREATE TABLE observations (
                        tenant_id VARCHAR NOT NULL,
                        schema_version UTINYINT NOT NULL,
                        route_index UTINYINT NOT NULL,
                        outcome VARCHAR NOT NULL,
                        duration_ms UINTEGER NOT NULL,
                        status USMALLINT,
                        ingested_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
                    );
                    INSERT INTO observations (tenant_id, schema_version, route_index, outcome, duration_ms)
                    VALUES ('tenant-a', 1, 1, 'success', 10);
                    CREATE TABLE batch_receipts (
                        tenant_id VARCHAR NOT NULL,
                        idempotency_key VARCHAR NOT NULL,
                        payload_sha256 VARCHAR NOT NULL,
                        accepted_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
                    );
                    INSERT INTO batch_receipts (tenant_id, idempotency_key, payload_sha256)
                    VALUES ('tenant-a', 'existing-key', 'existing-digest');
                    CREATE TABLE migration_blocker (
                        tenant_id VARCHAR NOT NULL,
                        status VARCHAR NOT NULL,
                        recorded_at TIMESTAMP NOT NULL
                    );
                    CREATE INDEX operation_receipt_tenant_status_recorded
                        ON migration_blocker (tenant_id, status, recorded_at);
                    CHECKPOINT;",
                )
                .unwrap();
        }

        assert!(open_store(&database).is_err());
        {
            let verify = Connection::open(&database).unwrap();
            let version: i64 = verify
                .query_row(
                    "SELECT MAX(version) FROM collector_schema_migrations",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            let observations: i64 = verify
                .query_row("SELECT COUNT(*) FROM observations", [], |row| row.get(0))
                .unwrap();
            let receipts: i64 = verify
                .query_row("SELECT COUNT(*) FROM batch_receipts", [], |row| row.get(0))
                .unwrap();
            let operation_table: i64 = verify
                .query_row(
                    "SELECT COUNT(*) FROM information_schema.tables WHERE table_name = 'operation_receipt_revisions'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(version, 2);
            assert_eq!(observations, 1);
            assert_eq!(receipts, 1);
            assert_eq!(operation_table, 0);
        }

        let repaired = Connection::open(&database).unwrap();
        repaired
            .execute("DROP INDEX operation_receipt_tenant_status_recorded", [])
            .unwrap();
        repaired
            .execute("DROP TABLE migration_blocker", [])
            .unwrap();
        drop(repaired);
        let migrated = open_store(&database).unwrap();
        let version: i64 = migrated
            .query_row(
                "SELECT MAX(version) FROM collector_schema_migrations",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(version, 7);
        drop(migrated);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn concurrent_duplicate_operation_receipt_updates_are_idempotent() {
        use std::sync::{Arc, Mutex};
        use std::thread;

        let directory = test_dir();
        let database = directory.join("operation-concurrency.duckdb");
        let connection = Arc::new(Mutex::new(open_store(&database).unwrap()));
        let receipt = sample_operation_receipt("tenant-a", "concurrent-operation");
        let first_connection = Arc::clone(&connection);
        let second_connection = Arc::clone(&connection);
        let first_receipt = receipt.clone();
        let second_receipt = receipt.clone();

        let first = thread::spawn(move || {
            let mut connection = first_connection.lock().unwrap();
            append_operation_receipt(&mut connection, "tenant-a", &first_receipt).unwrap()
        });
        let second = thread::spawn(move || {
            let mut connection = second_connection.lock().unwrap();
            append_operation_receipt(&mut connection, "tenant-a", &second_receipt).unwrap()
        });
        let outcomes = [first.join().unwrap(), second.join().unwrap()];
        assert!(outcomes.contains(&ReceiptUpdateOutcome::Inserted));
        assert!(outcomes.contains(&ReceiptUpdateOutcome::Duplicate));
        drop(connection);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn durable_receipt_metrics_count_latest_state_and_retries_per_tenant() {
        let directory = test_dir();
        let database = directory.join("receipt-metrics.duckdb");
        let mut connection = open_store(&database).unwrap();

        let queued = sample_operation_receipt("tenant-a", "queued-operation");
        append_operation_receipt(&mut connection, "tenant-a", &queued).unwrap();

        let mut attempted = sample_operation_receipt("tenant-a", "active-operation");
        append_operation_receipt(&mut connection, "tenant-a", &attempted).unwrap();
        attempted.revision = 2;
        attempted.status = ReceiptStatus::Attempted;
        attempted.updated_at = "2026-12-17T00:00:01Z".to_owned();
        attempted.attempt_count = 1;
        append_operation_receipt(&mut connection, "tenant-a", &attempted).unwrap();
        attempted.revision = 3;
        attempted.updated_at = "2026-12-17T00:00:02Z".to_owned();
        attempted.attempt_count = 2;
        attempted.retry_count = 1;
        append_operation_receipt(&mut connection, "tenant-a", &attempted).unwrap();

        let mut delivered = sample_operation_receipt("tenant-a", "delivered-operation");
        append_operation_receipt(&mut connection, "tenant-a", &delivered).unwrap();
        delivered.revision = 2;
        delivered.status = ReceiptStatus::Attempted;
        delivered.updated_at = "2026-12-17T00:00:01Z".to_owned();
        delivered.attempt_count = 1;
        append_operation_receipt(&mut connection, "tenant-a", &delivered).unwrap();
        delivered.revision = 3;
        delivered.status = ReceiptStatus::Delivered;
        delivered.updated_at = "2026-12-17T00:00:02Z".to_owned();
        append_operation_receipt(&mut connection, "tenant-a", &delivered).unwrap();

        let mut accepted = sample_operation_receipt("tenant-a", "accepted-operation");
        append_operation_receipt(&mut connection, "tenant-a", &accepted).unwrap();
        accepted.revision = 2;
        accepted.status = ReceiptStatus::Attempted;
        accepted.updated_at = "2026-12-17T00:00:01Z".to_owned();
        accepted.attempt_count = 1;
        append_operation_receipt(&mut connection, "tenant-a", &accepted).unwrap();
        accepted.revision = 3;
        accepted.status = ReceiptStatus::Accepted;
        accepted.updated_at = "2026-12-17T00:00:02Z".to_owned();
        append_operation_receipt(&mut connection, "tenant-a", &accepted).unwrap();

        let metrics = operation_receipt_metrics(&connection, "tenant-a").unwrap();
        assert_eq!(metrics.operations_total, 4);
        assert_eq!(metrics.operations_queued, 1);
        assert_eq!(metrics.operations_attempted, 1);
        assert_eq!(metrics.operations_accepted, 1);
        assert_eq!(metrics.operations_delivered, 1);
        assert_eq!(metrics.operation_retries_total, 1);
        assert!(metrics.oldest_active_operation_age_seconds > 0);
        assert!(metrics.oldest_queued_age_seconds > 0);
        assert!(metrics.worker_lag_seconds > 0);
        assert_eq!(metrics.stuck_operations_total, 3);
        let other_tenant = operation_receipt_metrics(&connection, "tenant-b").unwrap();
        assert_eq!(other_tenant.operations_total, 0);
        assert_eq!(other_tenant.operation_retries_total, 0);

        drop(connection);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn idempotent_replay_does_not_replace_original_correlation_or_trace_context() {
        let directory = test_dir();
        let database = directory.join("idempotent-trace-context.duckdb");
        let mut connection = open_store(&database).unwrap();
        let batch = sample_batch();
        let original_context = TraceContext {
            traceparent: "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01".to_owned(),
            tracestate: Some("congo=t61rcWkgMzE".to_owned()),
        };
        let replay_context = TraceContext {
            traceparent: "00-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-bbbbbbbbbbbbbbbb-01".to_owned(),
            tracestate: Some("vendor=replay".to_owned()),
        };

        let inserted = persist_batch_idempotent_with_context_for_tenant(
            &mut connection,
            "tenant-a",
            &batch,
            Some(("stable-key", "stable-payload-digest")),
            Some("checkout-request-01"),
            Some(&original_context),
        )
        .unwrap();
        assert_eq!(inserted, PersistOutcome::Inserted);

        let replay = persist_batch_idempotent_with_context_for_tenant(
            &mut connection,
            "tenant-a",
            &batch,
            Some(("stable-key", "stable-payload-digest")),
            Some("different-replay-id"),
            Some(&replay_context),
        )
        .unwrap();
        assert_eq!(replay, PersistOutcome::Duplicate);

        let (count, correlation_id, traceparent): (i64, Option<String>, Option<String>) =
            connection
                .query_row(
                    "SELECT COUNT(*), MIN(correlation_id), MIN(traceparent)
                     FROM observations WHERE tenant_id = ?",
                    params!["tenant-a"],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .unwrap();
        assert_eq!(count as usize, batch.events.len());
        assert_eq!(correlation_id.as_deref(), Some("checkout-request-01"));
        assert_eq!(
            traceparent.as_deref(),
            Some(original_context.traceparent.as_str())
        );

        drop(connection);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn telemetry_trace_context_is_persisted_and_exported_without_changing_batch_payloads() {
        let directory = test_dir();
        let database = directory.join("telemetry-trace.duckdb");
        let mut connection = open_store(&database).unwrap();
        let trace_context = TraceContext {
            traceparent: "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01".to_owned(),
            tracestate: Some("congo=t61rcWkgMzE,vendor=level-two-key".to_owned()),
        };

        let outcome = persist_batch_idempotent_with_context_for_tenant(
            &mut connection,
            "tenant-a",
            &sample_batch(),
            None,
            Some("checkout-request-01"),
            Some(&trace_context),
        )
        .unwrap();
        assert_eq!(outcome, PersistOutcome::Inserted);

        let stored: (Option<String>, Option<String>, Option<String>) = connection
            .query_row(
                "SELECT correlation_id, traceparent, tracestate
                 FROM observations WHERE tenant_id = ? LIMIT 1",
                params!["tenant-a"],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(
            stored,
            (
                Some("checkout-request-01".to_owned()),
                Some(trace_context.traceparent.clone()),
                trace_context.tracestate.clone()
            )
        );

        let parquet = directory.join("trace-context.parquet");
        export_parquet_for_tenant(&connection, "tenant-a", &parquet).unwrap();
        let escaped = parquet.to_string_lossy().replace('\'', "''");
        let sql = format!(
            "SELECT correlation_id, traceparent, tracestate FROM read_parquet('{escaped}') LIMIT 1"
        );
        let exported: (Option<String>, Option<String>, Option<String>) = connection
            .query_row(&sql, [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap();
        assert_eq!(exported, stored);

        drop(connection);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn receipt_history_survives_restart_and_tracks_retention_pruning() {
        let directory = test_dir();
        let database = directory.join("receipt-history-retention.duckdb");
        {
            let mut connection = open_store(&database).unwrap();
            let old = sample_operation_receipt("tenant-a", "history-old");
            append_operation_receipt(&mut connection, "tenant-a", &old).unwrap();
            connection
                .execute(
                    "UPDATE operation_receipt_revisions
                     SET recorded_at = CAST(CURRENT_TIMESTAMP AS TIMESTAMP) - INTERVAL '10 days'
                     WHERE tenant_id = ? AND operation_id = ?",
                    params!["tenant-a", "history-old"],
                )
                .unwrap();

            let recent = sample_operation_receipt("tenant-a", "history-recent");
            append_operation_receipt(&mut connection, "tenant-a", &recent).unwrap();
        }

        let mut reopened = open_store(&database).unwrap();
        let before_pruning =
            operation_receipt_history(&reopened, "tenant-a", "30d", "day", 300).unwrap();
        assert_eq!(
            before_pruning
                .series
                .iter()
                .map(|bucket| bucket.operations_created)
                .sum::<u64>(),
            2
        );
        assert_eq!(before_pruning.series.len(), 2);

        let pruned = prune_retention_for_tenant(&mut reopened, "tenant-a", 5).unwrap();
        assert_eq!(pruned.operation_receipt_revisions_deleted, 1);
        let after_pruning =
            operation_receipt_history(&reopened, "tenant-a", "30d", "day", 300).unwrap();
        assert_eq!(after_pruning.series.len(), 1);
        assert_eq!(
            after_pruning
                .series
                .iter()
                .map(|bucket| bucket.operations_created)
                .sum::<u64>(),
            1
        );

        drop(reopened);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn correlation_lookup_returns_latest_tenant_scoped_receipts_with_a_hard_limit() {
        let directory = test_dir();
        let database = directory.join("correlation-lookup.duckdb");
        let mut connection = open_store(&database).unwrap();

        let mut first = sample_operation_receipt("tenant-a", "corr-first");
        append_operation_receipt(&mut connection, "tenant-a", &first).unwrap();
        first.revision = 2;
        first.status = ReceiptStatus::Attempted;
        first.attempt_count = 1;
        first.updated_at = "2026-12-17T00:00:01Z".to_owned();
        append_operation_receipt(&mut connection, "tenant-a", &first).unwrap();

        let second = sample_operation_receipt("tenant-a", "corr-second");
        append_operation_receipt(&mut connection, "tenant-a", &second).unwrap();
        let other_tenant = sample_operation_receipt("tenant-b", "corr-other");
        append_operation_receipt(&mut connection, "tenant-b", &other_tenant).unwrap();

        let receipts = get_operation_receipts_by_correlation_id(
            &connection,
            "tenant-a",
            "checkout-request-01",
            50,
        )
        .unwrap();
        assert_eq!(receipts.len(), 2);
        assert_eq!(receipts[0].operation_id, "corr-first");
        assert_eq!(receipts[0].status, ReceiptStatus::Attempted);
        assert_eq!(receipts[1].operation_id, "corr-second");
        assert!(receipts
            .iter()
            .all(|receipt| receipt.tenant_id == "tenant-a"));

        let limited = get_operation_receipts_by_correlation_id(
            &connection,
            "tenant-a",
            "checkout-request-01",
            1,
        )
        .unwrap();
        assert_eq!(limited.len(), 1);
        assert_eq!(limited[0].operation_id, "corr-first");

        let isolated = get_operation_receipts_by_correlation_id(
            &connection,
            "tenant-b",
            "checkout-request-01",
            50,
        )
        .unwrap();
        assert_eq!(isolated.len(), 1);
        assert_eq!(isolated[0].operation_id, "corr-other");
        assert!(get_operation_receipts_by_correlation_id(
            &connection,
            "tenant-a",
            "invalid correlation id",
            20,
        )
        .is_err());
        assert!(get_operation_receipts_by_correlation_id(
            &connection,
            "tenant-a",
            "checkout-request-01",
            0,
        )
        .is_err());
        assert!(get_operation_receipts_by_correlation_id(
            &connection,
            "tenant-a",
            "checkout-request-01",
            51,
        )
        .is_err());

        drop(connection);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn durable_receipt_history_is_bucketed_tenant_scoped_and_privacy_minimized() {
        let directory = test_dir();
        let database = directory.join("receipt-history.duckdb");
        let mut connection = open_store(&database).unwrap();

        let mut delivered = sample_operation_receipt("tenant-a", "history-delivered");
        append_operation_receipt(&mut connection, "tenant-a", &delivered).unwrap();
        delivered.revision = 2;
        delivered.status = ReceiptStatus::Attempted;
        delivered.attempt_count = 1;
        delivered.updated_at = "2026-12-17T00:00:01Z".to_owned();
        append_operation_receipt(&mut connection, "tenant-a", &delivered).unwrap();
        delivered.revision = 3;
        delivered.status = ReceiptStatus::Attempted;
        delivered.attempt_count = 2;
        delivered.retry_count = 1;
        delivered.updated_at = "2026-12-17T00:00:02Z".to_owned();
        append_operation_receipt(&mut connection, "tenant-a", &delivered).unwrap();
        delivered.revision = 4;
        delivered.status = ReceiptStatus::Delivered;
        delivered.updated_at = "2026-12-17T00:00:03Z".to_owned();
        append_operation_receipt(&mut connection, "tenant-a", &delivered).unwrap();
        connection
            .execute(
                "UPDATE operation_receipt_revisions
                 SET recorded_at = CAST(CURRENT_TIMESTAMP AS TIMESTAMP) - INTERVAL '3 hours'
                 WHERE tenant_id = ? AND operation_id = ?",
                params!["tenant-a", "history-delivered"],
            )
            .unwrap();

        let mut failed = sample_operation_receipt("tenant-a", "history-failed");
        append_operation_receipt(&mut connection, "tenant-a", &failed).unwrap();
        failed.revision = 2;
        failed.status = ReceiptStatus::Attempted;
        failed.attempt_count = 1;
        failed.updated_at = "2026-12-17T00:00:01Z".to_owned();
        append_operation_receipt(&mut connection, "tenant-a", &failed).unwrap();
        failed.revision = 3;
        failed.status = ReceiptStatus::Failed;
        failed.updated_at = "2026-12-17T00:00:02Z".to_owned();
        failed.failure = Some(ReceiptFailure {
            category: FailureCategory::Consumer,
            code: "DESTINATION_REJECTED".to_owned(),
        });
        append_operation_receipt(&mut connection, "tenant-a", &failed).unwrap();
        connection
            .execute(
                "UPDATE operation_receipt_revisions
                 SET recorded_at = CAST(CURRENT_TIMESTAMP AS TIMESTAMP) - INTERVAL '1 hour'
                 WHERE tenant_id = ? AND operation_id = ?",
                params!["tenant-a", "history-failed"],
            )
            .unwrap();

        let queued = sample_operation_receipt("tenant-a", "history-queued");
        append_operation_receipt(&mut connection, "tenant-a", &queued).unwrap();

        let history =
            operation_receipt_history(&connection, "tenant-a", "24h", "hour", 300).unwrap();
        assert_eq!(history.window, "24h");
        assert_eq!(history.bucket, "hour");
        assert_eq!(history.stuck_after_seconds, 300);
        assert_eq!(history.series.len(), 3);
        assert_eq!(
            history
                .series
                .iter()
                .map(|bucket| bucket.operations_created)
                .sum::<u64>(),
            3
        );
        assert_eq!(
            history
                .series
                .iter()
                .map(|bucket| bucket.attempts)
                .sum::<u64>(),
            3
        );
        assert_eq!(
            history
                .series
                .iter()
                .map(|bucket| bucket.operations_delivered)
                .sum::<u64>(),
            1
        );
        assert_eq!(
            history
                .series
                .iter()
                .map(|bucket| bucket.operations_failed)
                .sum::<u64>(),
            1
        );
        assert_eq!(
            history
                .series
                .iter()
                .map(|bucket| bucket.retries_total)
                .sum::<u64>(),
            1
        );
        assert!(history.series.iter().any(|bucket| {
            bucket
                .average_delivery_latency_seconds
                .is_some_and(|seconds| seconds >= 3.0)
        }));
        assert_eq!(
            history.failure_distribution,
            vec![OperationFailureDistribution {
                category: "consumer".to_owned(),
                total: 1,
            }]
        );
        assert!(history.oldest_queued_age_seconds > 0);
        assert_eq!(history.stuck_operations_total, 1);
        assert_eq!(history.worker_lag_seconds, 0);

        let other_tenant =
            operation_receipt_history(&connection, "tenant-b", "24h", "hour", 300).unwrap();
        assert!(other_tenant.series.is_empty());
        assert!(other_tenant.failure_distribution.is_empty());
        assert_eq!(other_tenant.stuck_operations_total, 0);
        assert!(operation_receipt_history(&connection, "tenant-a", "90d", "hour", 300).is_err());
        assert!(operation_receipt_history(&connection, "tenant-a", "24h", "minute", 300).is_err());
        assert!(operation_receipt_history(&connection, "tenant-a", "24h", "hour", 1).is_err());

        let serialized = serde_json::to_string(&history).unwrap();
        assert!(!serialized.contains("operation_id"));
        assert!(!serialized.contains("payload"));
        assert!(!serialized.contains("destination_ref"));

        drop(connection);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn schema_v3_to_v7_migration_adds_trace_and_correlation_columns() {
        let directory = test_dir();
        let database = directory.join("v3-tracestate.duckdb");
        {
            let legacy = Connection::open(&database).unwrap();
            legacy
                .execute_batch(
                    "CREATE TABLE collector_schema_migrations (
                        version INTEGER PRIMARY KEY,
                        applied_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
                    );
                    INSERT INTO collector_schema_migrations (version) VALUES (1), (2), (3);
                    CREATE TABLE observations (
                        schema_version UTINYINT NOT NULL,
                        route_index UTINYINT NOT NULL,
                        outcome VARCHAR NOT NULL,
                        duration_ms UINTEGER NOT NULL,
                        status USMALLINT,
                        ingested_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
                        tenant_id VARCHAR NOT NULL
                    );
                    INSERT INTO observations (schema_version, route_index, outcome, duration_ms, status, tenant_id)
                    VALUES (1, 0, 'success', 12, 200, 'tenant-a');
                    CREATE TABLE operation_receipt_revisions (
                        tenant_id VARCHAR NOT NULL,
                        operation_id VARCHAR NOT NULL,
                        revision UBIGINT NOT NULL CHECK (revision >= 1),
                        schema_version UTINYINT NOT NULL CHECK (schema_version = 1),
                        producer_id VARCHAR NOT NULL,
                        consumer_id VARCHAR NOT NULL,
                        destination_ref VARCHAR NOT NULL,
                        status VARCHAR NOT NULL CHECK (status IN ('queued', 'attempted', 'accepted', 'delivered', 'failed', 'expired')),
                        created_at VARCHAR NOT NULL,
                        updated_at VARCHAR NOT NULL,
                        expires_at VARCHAR NOT NULL,
                        attempt_count UBIGINT NOT NULL,
                        retry_count UBIGINT NOT NULL CHECK (retry_count <= attempt_count),
                        correlation_id VARCHAR,
                        traceparent VARCHAR,
                        failure_category VARCHAR,
                        failure_code VARCHAR,
                        receipt_json VARCHAR NOT NULL,
                        recorded_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
                        PRIMARY KEY (tenant_id, operation_id, revision),
                        CHECK (
                            (status = 'failed' AND failure_category IS NOT NULL AND failure_code IS NOT NULL)
                            OR (status <> 'failed' AND failure_category IS NULL AND failure_code IS NULL)
                        ),
                        CHECK (status <> 'queued' OR (attempt_count = 0 AND retry_count = 0)),
                        CHECK (status NOT IN ('attempted', 'accepted', 'delivered', 'failed') OR attempt_count >= 1)
                    );
                    CREATE INDEX operation_receipt_tenant_status_recorded
                        ON operation_receipt_revisions (tenant_id, status, recorded_at);
                    CREATE INDEX operation_receipt_tenant_recorded
                        ON operation_receipt_revisions (tenant_id, recorded_at);",
                )
                .unwrap();

            let mut legacy_receipt = sample_operation_receipt("tenant-a", "legacy-operation");
            legacy_receipt.tracestate = None;
            let receipt_json = serde_json::to_string(&legacy_receipt).unwrap();
            legacy
                .execute(
                    "INSERT INTO operation_receipt_revisions (
                        tenant_id, operation_id, revision, schema_version, producer_id,
                        consumer_id, destination_ref, status, created_at, updated_at,
                        expires_at, attempt_count, retry_count, correlation_id, traceparent,
                        failure_category, failure_code, receipt_json
                     ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    params![
                        legacy_receipt.tenant_id,
                        legacy_receipt.operation_id,
                        legacy_receipt.revision,
                        legacy_receipt.schema_version,
                        legacy_receipt.producer_id,
                        legacy_receipt.consumer_id,
                        legacy_receipt.destination_ref,
                        legacy_receipt.status.as_str(),
                        legacy_receipt.created_at,
                        legacy_receipt.updated_at,
                        legacy_receipt.expires_at,
                        legacy_receipt.attempt_count,
                        legacy_receipt.retry_count,
                        legacy_receipt.correlation_id,
                        legacy_receipt.traceparent,
                        Option::<&str>::None,
                        Option::<&str>::None,
                        receipt_json
                    ],
                )
                .unwrap();
        }

        let mut migrated = open_store(&database).unwrap();
        let version: i64 = migrated
            .query_row(
                "SELECT MAX(version) FROM collector_schema_migrations",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(version, 7);
        let correlation_index_count: i64 = migrated
            .query_row(
                "SELECT COUNT(*) FROM duckdb_indexes()
                 WHERE index_name = 'operation_receipt_tenant_correlation_updated'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(correlation_index_count, 1);
        let observation_context_columns: i64 = migrated
            .query_row(
                "SELECT COUNT(*) FROM information_schema.columns
                 WHERE table_name = 'observations'
                   AND column_name IN ('correlation_id', 'traceparent', 'tracestate')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(observation_context_columns, 3);
        let legacy = get_operation_receipt(&migrated, "tenant-a", "legacy-operation")
            .unwrap()
            .unwrap();
        assert_eq!(legacy.tracestate, None);

        let current = sample_operation_receipt("tenant-a", "current-operation");
        append_operation_receipt(&mut migrated, "tenant-a", &current).unwrap();
        let stored: Option<String> = migrated
            .query_row(
                "SELECT tracestate FROM operation_receipt_revisions WHERE tenant_id = ? AND operation_id = ?",
                params!["tenant-a", "current-operation"],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            stored.as_deref(),
            Some("congo=t61rcWkgMzE,vendor=level-two-key")
        );
        drop(migrated);

        let reopened = open_store(&database).unwrap();
        let persisted = get_operation_receipt(&reopened, "tenant-a", "current-operation")
            .unwrap()
            .unwrap();
        assert_eq!(persisted.tracestate, current.tracestate);
        drop(reopened);
        fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn operation_receipt_crash_child() {
        let Ok(database) = env::var("RESILIENT_DELIVERY_CRASH_DB") else {
            return;
        };
        let mode = env::var("RESILIENT_DELIVERY_CRASH_MODE").expect("crash mode");
        let mut connection = open_store(&database).unwrap();
        let receipt = sample_operation_receipt("tenant-a", "crash-recovery-operation");

        match mode.as_str() {
            "before_commit" => {
                let transaction = connection.transaction().unwrap();
                receipt.validate_for_tenant("tenant-a").unwrap();
                receipt.validate_initial().unwrap();
                insert_operation_receipt_revision(&transaction, &receipt).unwrap();
                std::process::exit(86);
            }
            "after_commit" => {
                assert_eq!(
                    append_operation_receipt(&mut connection, "tenant-a", &receipt).unwrap(),
                    ReceiptUpdateOutcome::Inserted
                );
                std::process::exit(86);
            }
            other => panic!("unsupported crash mode: {other}"),
        }
    }

    #[test]
    fn operation_receipt_recovery_is_atomic_across_process_crash_boundaries() {
        for (mode, committed) in [("before_commit", false), ("after_commit", true)] {
            let directory = test_dir();
            let database = directory.join("crash-recovery.duckdb");
            drop(open_store(&database).unwrap());

            let status = Command::new(env::current_exe().unwrap())
                .arg("--exact")
                .arg("storage::tests::operation_receipt_crash_child")
                .arg("--nocapture")
                .env("RESILIENT_DELIVERY_CRASH_DB", &database)
                .env("RESILIENT_DELIVERY_CRASH_MODE", mode)
                .status()
                .unwrap();
            assert_eq!(
                status.code(),
                Some(86),
                "child must terminate abruptly at the {mode} boundary"
            );

            let mut reopened = open_store(&database).unwrap();
            let recovered =
                get_operation_receipt(&reopened, "tenant-a", "crash-recovery-operation").unwrap();
            let expected = sample_operation_receipt("tenant-a", "crash-recovery-operation");

            if committed {
                assert_eq!(recovered, Some(expected.clone()));
                assert_eq!(
                    append_operation_receipt(&mut reopened, "tenant-a", &expected).unwrap(),
                    ReceiptUpdateOutcome::Duplicate,
                    "replay after an ambiguous post-commit crash must be idempotent"
                );
            } else {
                assert_eq!(recovered, None);
                assert_eq!(
                    append_operation_receipt(&mut reopened, "tenant-a", &expected).unwrap(),
                    ReceiptUpdateOutcome::Inserted,
                    "an uncommitted revision must not survive process termination"
                );
            }

            drop(reopened);
            fs::remove_dir_all(directory).unwrap();
        }
    }
}

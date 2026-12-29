use axum::body::Bytes;
use axum::{
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    routing::{get, post},
    Json, Router,
};
use duckdb::Connection;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Instant,
};
use subtle::ConstantTimeEq;
use tokio::sync::{mpsc, oneshot};

pub mod envelope;
pub mod receipt;
pub mod storage;
pub mod vault_transit;
pub use envelope::{
    canonical_signing_bytes, EnvelopeError, KeyringError, LocalEd25519KeyProvider,
    LocalSigningKeyConfig, ProviderSignature, SignatureAlgorithm, SignedEnvelope,
    SigningKeyConfig, SigningKeyProvider, StaticKeyring, VerificationKey,
    VerificationKeyProvider, VerifiedEnvelope,
};
pub use vault_transit::{
    VaultTransitKeyConfig, VaultTransitKeyProvider, VaultTransitProviderConfig,
    KEY_PROVIDER_CONTRACT_VERSION,
};
pub use receipt::{
    parse_trace_context, validate_correlation_id, FailureCategory, OperationReceipt, ReceiptError,
    ReceiptFailure, ReceiptStatus, ReceiptUpdateOutcome, TraceContext,
};
pub use storage::{
    append_operation_receipt, compact_store, export_parquet, export_parquet_for_tenant,
    get_operation_receipt, get_operation_receipts_by_correlation_id, open_store,
    operation_receipt_history, operation_receipt_history_from_path,
    operation_receipt_metrics_from_path, persist_batch, persist_batch_for_tenant,
    persist_batch_for_tenant_with_context, persist_batch_for_tenant_with_trace_context,
    persist_batch_idempotent, persist_batch_idempotent_for_tenant,
    persist_batch_idempotent_with_context_for_tenant,
    persist_batch_idempotent_with_trace_context_for_tenant, prune_retention,
    prune_retention_for_tenant, read_operation_receipt_from_path,
    read_operation_receipts_by_correlation_id_from_path, IdempotencyConflict,
    OperationFailureDistribution, OperationReceiptHistory, OperationReceiptHistoryBucket,
    PersistOutcome, RetentionSummary, DEFAULT_STUCK_OPERATION_THRESHOLD_SECONDS,
};

pub const MAX_BODY_BYTES: usize = 64 * 1024;
pub const MAX_BATCH_EVENTS: usize = 100;
pub const DEFAULT_QUEUE_CAPACITY: usize = 256;
pub const MAX_TENANT_TOKENS: usize = 1000;
const RATE_CAPACITY: f64 = 30.0;
const RATE_PER_SECOND: f64 = 2.0;

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Success,
    NetworkError,
    HttpError,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Observation {
    pub schema_version: u8,
    pub route_index: u8,
    pub outcome: Outcome,
    pub duration_ms: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TelemetryBatch {
    pub schema_version: u8,
    pub events: Vec<Observation>,
}

impl TelemetryBatch {
    pub(crate) fn validate(&self) -> Result<(), ApiError> {
        if self.schema_version != 1
            || self.events.is_empty()
            || self.events.len() > MAX_BATCH_EVENTS
        {
            return Err(ApiError::BadRequest);
        }
        for event in &self.events {
            if event.schema_version != 1
                || event.route_index > 31
                || event.duration_ms > 600_000
                || event
                    .status
                    .is_some_and(|status| !(100..=599).contains(&status))
            {
                return Err(ApiError::BadRequest);
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TenantCredential {
    pub tenant_id: String,
    pub token: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitError {
    Storage,
    IdempotencyConflict,
    SignatureRequired,
    SigningUnavailable,
    InvalidSignature,
}

pub struct QueuedBatch {
    pub tenant_id: String,
    pub batch: TelemetryBatch,
    pub idempotency: Option<(String, String)>,
    pub correlation_id: Option<String>,
    pub trace_context: Option<TraceContext>,
    pub acknowledgement: oneshot::Sender<Result<PersistOutcome, CommitError>>,
    _pending_permit: PendingPermit,
}

struct PendingPermit {
    tenant_id: String,
    pending: Arc<Mutex<HashMap<String, usize>>>,
}

impl Drop for PendingPermit {
    fn drop(&mut self) {
        if let Ok(mut pending) = self.pending.lock() {
            if let Some(count) = pending.get_mut(&self.tenant_id) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    pending.remove(&self.tenant_id);
                }
            }
        }
    }
}

#[derive(Default)]
struct CollectorMetrics {
    requests_total: AtomicU64,
    batches_committed_total: AtomicU64,
    events_committed_total: AtomicU64,
    batches_deduplicated_total: AtomicU64,
    auth_failures_total: AtomicU64,
    key_provider_errors_total: AtomicU64,
    invalid_batches_total: AtomicU64,
    rate_limited_total: AtomicU64,
    queue_rejected_total: AtomicU64,
    storage_errors_total: AtomicU64,
    idempotency_conflicts_total: AtomicU64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct MetricsSnapshot {
    pub requests_total: u64,
    pub batches_committed_total: u64,
    pub events_committed_total: u64,
    pub batches_deduplicated_total: u64,
    pub auth_failures_total: u64,
    pub key_provider_errors_total: u64,
    pub invalid_batches_total: u64,
    pub rate_limited_total: u64,
    pub queue_rejected_total: u64,
    pub storage_errors_total: u64,
    pub idempotency_conflicts_total: u64,
    pub queue_capacity: usize,
    pub queue_available: usize,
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

#[derive(Clone)]
struct AppState {
    credentials: Vec<([u8; 32], String)>,
    sender: mpsc::Sender<QueuedBatch>,
    limiter: Arc<Mutex<HashMap<String, TokenBucket>>>,
    metrics: Arc<CollectorMetrics>,
    tenant_metrics: Arc<Mutex<HashMap<String, Arc<CollectorMetrics>>>>,
    pending: Arc<Mutex<HashMap<String, usize>>>,
    per_tenant_queue_capacity: usize,
    rate_capacity: f64,
    rate_per_second: f64,
    database_path: Option<Arc<PathBuf>>,
    database_connection: Option<Arc<Mutex<Connection>>>,
    signing_key_provider: Option<Arc<dyn VerificationKeyProvider>>,
    require_signed_envelopes: bool,
}

impl AppState {
    fn metrics_for(&self, tenant_id: &str) -> Arc<CollectorMetrics> {
        let mut metrics = self
            .tenant_metrics
            .lock()
            .expect("tenant metrics lock poisoned");
        metrics
            .entry(tenant_id.to_owned())
            .or_insert_with(|| Arc::new(CollectorMetrics::default()))
            .clone()
    }

    fn snapshot(&self, tenant_id: &str) -> MetricsSnapshot {
        let metrics = self.metrics_for(tenant_id);
        let pending = self
            .pending
            .lock()
            .map(|counts| counts.get(tenant_id).copied().unwrap_or_default())
            .unwrap_or(self.per_tenant_queue_capacity);
        let load = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
        MetricsSnapshot {
            requests_total: load(&metrics.requests_total),
            batches_committed_total: load(&metrics.batches_committed_total),
            events_committed_total: load(&metrics.events_committed_total),
            batches_deduplicated_total: load(&metrics.batches_deduplicated_total),
            // Failed credentials cannot be attributed to a tenant safely.
            auth_failures_total: 0,
            key_provider_errors_total: load(&metrics.key_provider_errors_total),
            invalid_batches_total: load(&metrics.invalid_batches_total),
            rate_limited_total: load(&metrics.rate_limited_total),
            queue_rejected_total: load(&metrics.queue_rejected_total),
            storage_errors_total: load(&metrics.storage_errors_total),
            idempotency_conflicts_total: load(&metrics.idempotency_conflicts_total),
            // Expose only this tenant's admission quota and occupancy. The
            // shared channel's global capacity would leak other tenants' load.
            queue_capacity: self.per_tenant_queue_capacity,
            queue_available: self.per_tenant_queue_capacity.saturating_sub(pending),
            operations_total: 0,
            operations_queued: 0,
            operations_attempted: 0,
            operations_accepted: 0,
            operations_delivered: 0,
            operations_failed: 0,
            operations_expired: 0,
            operation_retries_total: 0,
            oldest_active_operation_age_seconds: 0,
            oldest_queued_age_seconds: 0,
            worker_lag_seconds: 0,
            stuck_operations_total: 0,
        }
    }

    fn reserve_pending(&self, tenant_id: &str) -> Option<PendingPermit> {
        let mut pending = self.pending.lock().ok()?;
        let count = pending.entry(tenant_id.to_owned()).or_default();
        if *count >= self.per_tenant_queue_capacity {
            return None;
        }
        *count += 1;
        Some(PendingPermit {
            tenant_id: tenant_id.to_owned(),
            pending: self.pending.clone(),
        })
    }
}

struct TokenBucket {
    tokens: f64,
    last_refill: Instant,
    capacity: f64,
    refill_per_second: f64,
}

impl TokenBucket {
    fn new(capacity: f64, refill_per_second: f64) -> Self {
        Self {
            tokens: capacity,
            last_refill: Instant::now(),
            capacity,
            refill_per_second,
        }
    }

    fn allow(&mut self) -> bool {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_refill).as_secs_f64();
        self.tokens = (self.tokens + elapsed * self.refill_per_second).min(self.capacity);
        self.last_refill = now;
        if self.tokens < 1.0 {
            false
        } else {
            self.tokens -= 1.0;
            true
        }
    }
}

#[derive(Debug)]
enum ApiError {
    Unauthorized,
    TooManyRequests,
    Unavailable,
    BadRequest,
    IdempotencyConflict,
    SignatureRequired,
    SigningUnavailable,
    InvalidSignature,
}

impl ApiError {
    fn response(self) -> (StatusCode, &'static str) {
        match self {
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized"),
            Self::TooManyRequests => (StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
            Self::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, "storage_unavailable"),
            Self::BadRequest => (StatusCode::BAD_REQUEST, "invalid_batch"),
            Self::IdempotencyConflict => (StatusCode::CONFLICT, "idempotency_conflict"),
            Self::SignatureRequired => (StatusCode::FORBIDDEN, "signed_envelope_required"),
            Self::SigningUnavailable => (StatusCode::SERVICE_UNAVAILABLE, "signing_unavailable"),
            Self::InvalidSignature => (StatusCode::UNAUTHORIZED, "invalid_signature"),
        }
    }
}

pub fn router(bearer_token: &str, queue_capacity: usize) -> (Router, mpsc::Receiver<QueuedBatch>) {
    router_with_tokens(&[bearer_token.to_owned()], queue_capacity)
}

/// Creates an ingestion router with one independent rate-limit bucket per
/// bearer token. Tokens are hashed immediately; raw credentials are not retained.
pub fn router_with_tokens(
    tokens: &[String],
    queue_capacity: usize,
) -> (Router, mpsc::Receiver<QueuedBatch>) {
    router_with_tokens_and_limits(tokens, queue_capacity, RATE_CAPACITY, RATE_PER_SECOND)
}

pub fn router_with_tokens_and_limits(
    tokens: &[String],
    queue_capacity: usize,
    rate_capacity: f64,
    rate_per_second: f64,
) -> (Router, mpsc::Receiver<QueuedBatch>) {
    let credentials = tokens
        .iter()
        .enumerate()
        .map(|(index, token)| TenantCredential {
            tenant_id: if tokens.len() == 1 {
                "legacy".to_owned()
            } else {
                format!("tenant-{index}")
            },
            token: token.clone(),
        })
        .collect::<Vec<_>>();
    router_with_tenant_credentials_and_limits(
        &credentials,
        queue_capacity,
        rate_capacity,
        rate_per_second,
    )
}

pub fn router_with_tenant_credentials(
    credentials: &[TenantCredential],
    queue_capacity: usize,
) -> (Router, mpsc::Receiver<QueuedBatch>) {
    router_with_tenant_credentials_and_limits(
        credentials,
        queue_capacity,
        RATE_CAPACITY,
        RATE_PER_SECOND,
    )
}

pub fn router_with_tenant_credentials_and_limits(
    credentials: &[TenantCredential],
    queue_capacity: usize,
    rate_capacity: f64,
    rate_per_second: f64,
) -> (Router, mpsc::Receiver<QueuedBatch>) {
    router_with_tenant_credentials_and_limits_and_store(
        credentials,
        queue_capacity,
        rate_capacity,
        rate_per_second,
        None,
    )
}

struct RouterDatabaseAndSigning {
    database_path: Option<PathBuf>,
    database_connection: Option<Arc<Mutex<Connection>>>,
    signing_key_provider: Option<Arc<dyn VerificationKeyProvider>>,
    require_signed_envelopes: bool,
}

pub fn router_with_tenant_credentials_and_limits_and_store(
    credentials: &[TenantCredential],
    queue_capacity: usize,
    rate_capacity: f64,
    rate_per_second: f64,
    database_path: Option<PathBuf>,
) -> (Router, mpsc::Receiver<QueuedBatch>) {
    router_with_tenant_credentials_and_limits_and_database(
        credentials,
        queue_capacity,
        rate_capacity,
        rate_per_second,
        RouterDatabaseAndSigning {
            database_path,
            database_connection: None,
            signing_key_provider: None,
            require_signed_envelopes: false,
        },
    )
}

pub fn router_with_tenant_credentials_and_limits_and_connection(
    credentials: &[TenantCredential],
    queue_capacity: usize,
    rate_capacity: f64,
    rate_per_second: f64,
    database_connection: Option<Arc<Mutex<Connection>>>,
) -> (Router, mpsc::Receiver<QueuedBatch>) {
    router_with_tenant_credentials_and_limits_and_database(
        credentials,
        queue_capacity,
        rate_capacity,
        rate_per_second,
        RouterDatabaseAndSigning {
            database_path: None,
            database_connection,
            signing_key_provider: None,
            require_signed_envelopes: false,
        },
    )
}

pub fn router_with_tenant_credentials_and_limits_and_connection_and_signing(
    credentials: &[TenantCredential],
    queue_capacity: usize,
    rate_capacity: f64,
    rate_per_second: f64,
    database_connection: Option<Arc<Mutex<Connection>>>,
    signing_key_provider: Option<Arc<dyn VerificationKeyProvider>>,
    require_signed_envelopes: bool,
) -> (Router, mpsc::Receiver<QueuedBatch>) {
    router_with_tenant_credentials_and_limits_and_database(
        credentials,
        queue_capacity,
        rate_capacity,
        rate_per_second,
        RouterDatabaseAndSigning {
            database_path: None,
            database_connection,
            signing_key_provider,
            require_signed_envelopes,
        },
    )
}

fn router_with_tenant_credentials_and_limits_and_database(
    credentials: &[TenantCredential],
    queue_capacity: usize,
    rate_capacity: f64,
    rate_per_second: f64,
    storage_and_signing: RouterDatabaseAndSigning,
) -> (Router, mpsc::Receiver<QueuedBatch>) {
    let RouterDatabaseAndSigning {
        database_path,
        database_connection,
        signing_key_provider,
        require_signed_envelopes,
    } = storage_and_signing;
    assert!(rate_capacity.is_finite() && (1.0..=1_000_000.0).contains(&rate_capacity));
    assert!(rate_per_second.is_finite() && (0.01..=1_000_000.0).contains(&rate_per_second));
    assert!(
        !credentials.is_empty(),
        "at least one tenant credential is required"
    );
    assert!(
        credentials.len() <= MAX_TENANT_TOKENS,
        "tenant credential count exceeds configured safety limit"
    );

    let mut token_digests = Vec::with_capacity(credentials.len());
    for credential in credentials {
        assert!(
            !credential.tenant_id.is_empty()
                && credential.tenant_id.len() <= 128
                && credential
                    .tenant_id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte)),
            "tenant IDs must be 1-128 ASCII letters, digits, '.', '_' or '-'"
        );
        assert!(
            !credential.token.is_empty(),
            "tenant tokens must not be empty"
        );
        token_digests.push(Sha256::digest(credential.token.as_bytes()).into());
    }
    let mut unique = token_digests.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(
        unique.len(),
        token_digests.len(),
        "collector tokens must be unique"
    );
    let credential_map = token_digests
        .into_iter()
        .zip(
            credentials
                .iter()
                .map(|credential| credential.tenant_id.clone()),
        )
        .collect();

    let (sender, receiver) = mpsc::channel(queue_capacity.max(1));
    let state = AppState {
        credentials: credential_map,
        sender,
        database_path: database_path.map(Arc::new),
        database_connection,
        signing_key_provider,
        require_signed_envelopes,
        limiter: Arc::new(Mutex::new(HashMap::new())),
        metrics: Arc::new(CollectorMetrics::default()),
        tenant_metrics: Arc::new(Mutex::new(HashMap::new())),
        pending: Arc::new(Mutex::new(HashMap::new())),
        // Include the single item held by the storage worker in each
        // tenant's bounded in-flight share, in addition to channel capacity.
        per_tenant_queue_capacity: queue_capacity.max(1).saturating_add(1).div_ceil(
            credentials
                .iter()
                .map(|credential| credential.tenant_id.as_str())
                .collect::<std::collections::HashSet<_>>()
                .len(),
        ),
        rate_capacity,
        rate_per_second,
    };
    let app = Router::new()
        .route("/healthz", get(|| async { StatusCode::NO_CONTENT }))
        .route("/readyz", get(|| async { StatusCode::NO_CONTENT }))
        .route("/metrics", get(metrics))
        .route("/metrics/history", get(metrics_history))
        .route("/v1/operations", get(operation_receipts_by_correlation_id))
        .route("/v1/operations/:operation_id", get(operation_receipt))
        .route("/v1/telemetry/batches", post(ingest))
        .route("/v1/telemetry/signed-batches", post(ingest_signed))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(state);
    (app, receiver)
}

async fn ingest(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, (StatusCode, &'static str)> {
    let tenant_id = match authenticate(&state, &headers) {
        Ok(identity) => identity,
        Err(error) => {
            state
                .metrics
                .auth_failures_total
                .fetch_add(1, Ordering::Relaxed);
            return Err(error.response());
        }
    };
    let metrics = state.metrics_for(&tenant_id);
    metrics.requests_total.fetch_add(1, Ordering::Relaxed);
    if state.require_signed_envelopes {
        return Err(ApiError::SignatureRequired.response());
    }
    let batch: TelemetryBatch = match serde_json::from_slice(&body) {
        Ok(batch) => batch,
        Err(_) => {
            metrics
                .invalid_batches_total
                .fetch_add(1, Ordering::Relaxed);
            return Err(ApiError::BadRequest.response());
        }
    };
    let payload_digest = format!("{:x}", Sha256::digest(&body));
    enqueue_batch(state, tenant_id, headers, batch, payload_digest, metrics).await
}

async fn ingest_signed(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, (StatusCode, &'static str)> {
    let tenant_id = match authenticate(&state, &headers) {
        Ok(identity) => identity,
        Err(error) => {
            state
                .metrics
                .auth_failures_total
                .fetch_add(1, Ordering::Relaxed);
            return Err(error.response());
        }
    };
    let metrics = state.metrics_for(&tenant_id);
    metrics.requests_total.fetch_add(1, Ordering::Relaxed);
    let Some(key_provider) = state.signing_key_provider.as_ref() else {
        metrics
            .key_provider_errors_total
            .fetch_add(1, Ordering::Relaxed);
        return Err(ApiError::SigningUnavailable.response());
    };
    let envelope: SignedEnvelope = match serde_json::from_slice(&body) {
        Ok(envelope) => envelope,
        Err(_) => {
            metrics
                .invalid_batches_total
                .fetch_add(1, Ordering::Relaxed);
            return Err(ApiError::BadRequest.response());
        }
    };
    let provider = Arc::clone(key_provider);
    let verification_tenant = tenant_id.clone();
    let verification = tokio::task::spawn_blocking(move || {
        envelope.verify(&verification_tenant, provider.as_ref())
    })
    .await;
    let verified = match verification {
        Ok(Ok(verified)) => verified,
        Ok(Err(
            EnvelopeError::KeyProviderUnavailable
            | EnvelopeError::KeyProviderMisconfigured
            | EnvelopeError::KeyProviderMismatch,
        )) | Err(_) => {
            metrics
                .key_provider_errors_total
                .fetch_add(1, Ordering::Relaxed);
            return Err(ApiError::SigningUnavailable.response());
        }
        Ok(Err(
            EnvelopeError::InvalidSchemaVersion
            | EnvelopeError::UnsupportedAlgorithm
            | EnvelopeError::InvalidKeyId
            | EnvelopeError::InvalidCanonicalPayload,
        )) => {
            metrics
                .invalid_batches_total
                .fetch_add(1, Ordering::Relaxed);
            return Err(ApiError::BadRequest.response());
        }
        Ok(Err(_)) => {
            state
                .metrics
                .auth_failures_total
                .fetch_add(1, Ordering::Relaxed);
            return Err(ApiError::InvalidSignature.response());
        }
    };
    let payload_digest = format!("{:x}", Sha256::digest(&verified.payload_identity_bytes));
    enqueue_batch(
        state,
        tenant_id,
        headers,
        verified.payload,
        payload_digest,
        metrics,
    )
    .await
}

async fn enqueue_batch(
    state: AppState,
    tenant_id: String,
    headers: HeaderMap,
    batch: TelemetryBatch,
    payload_digest: String,
    metrics: Arc<CollectorMetrics>,
) -> Result<StatusCode, (StatusCode, &'static str)> {
    if batch.validate().is_err() {
        metrics
            .invalid_batches_total
            .fetch_add(1, Ordering::Relaxed);
        return Err(ApiError::BadRequest.response());
    }
    let event_count = batch.events.len() as u64;

    let correlation_id = match headers.get("x-correlation-id") {
        None => None,
        Some(value) => match value.to_str() {
            Ok(value) if validate_correlation_id(value).is_ok() => Some(value.to_owned()),
            _ => {
                metrics
                    .invalid_batches_total
                    .fetch_add(1, Ordering::Relaxed);
                return Err(ApiError::BadRequest.response());
            }
        },
    };

    let traceparent = match headers
        .get("traceparent")
        .map(|value| value.to_str().map(str::to_owned))
        .transpose()
    {
        Ok(value) => value,
        Err(_) => {
            metrics
                .invalid_batches_total
                .fetch_add(1, Ordering::Relaxed);
            return Err(ApiError::BadRequest.response());
        }
    };
    let tracestate = match headers
        .get("tracestate")
        .map(|value| value.to_str().map(str::to_owned))
        .transpose()
    {
        Ok(value) => value,
        Err(_) => {
            metrics
                .invalid_batches_total
                .fetch_add(1, Ordering::Relaxed);
            return Err(ApiError::BadRequest.response());
        }
    };
    let trace_context = match parse_trace_context(traceparent.as_deref(), tracestate.as_deref()) {
        Ok(context) => context,
        Err(_) => {
            metrics
                .invalid_batches_total
                .fetch_add(1, Ordering::Relaxed);
            return Err(ApiError::BadRequest.response());
        }
    };

    let idempotency = match headers.get("idempotency-key") {
        None => None,
        Some(value) => {
            let key = value
                .to_str()
                .map_err(|_| ApiError::BadRequest.response())?;
            if key.is_empty() || key.len() > 128 || !key.bytes().all(|byte| byte.is_ascii_graphic())
            {
                return Err(ApiError::BadRequest.response());
            }
            let digest = payload_digest.clone();
            // Scope receipt keys to the authenticated tenant so two tenants
            // can safely choose the same client-generated idempotency key.
            let scoped_key = format!("{tenant_id}:{key}");
            Some((scoped_key, digest))
        }
    };

    let allowed = state
        .limiter
        .lock()
        .map(|mut limiters| {
            limiters
                .entry(tenant_id.clone())
                .or_insert_with(|| TokenBucket::new(state.rate_capacity, state.rate_per_second))
                .allow()
        })
        .unwrap_or(false);
    if !allowed {
        metrics.rate_limited_total.fetch_add(1, Ordering::Relaxed);
        return Err(ApiError::TooManyRequests.response());
    }

    let Some(pending_permit) = state.reserve_pending(&tenant_id) else {
        metrics.queue_rejected_total.fetch_add(1, Ordering::Relaxed);
        return Err(ApiError::Unavailable.response());
    };
    let (acknowledgement, committed) = oneshot::channel();
    if state
        .sender
        .try_send(QueuedBatch {
            tenant_id,
            batch,
            idempotency,
            correlation_id,
            trace_context,
            acknowledgement,
            _pending_permit: pending_permit,
        })
        .is_err()
    {
        metrics.queue_rejected_total.fetch_add(1, Ordering::Relaxed);
        return Err(ApiError::Unavailable.response());
    }

    match committed.await {
        Ok(Ok(PersistOutcome::Inserted)) => {
            metrics
                .batches_committed_total
                .fetch_add(1, Ordering::Relaxed);
            metrics
                .events_committed_total
                .fetch_add(event_count, Ordering::Relaxed);
            Ok(StatusCode::ACCEPTED)
        }
        Ok(Ok(PersistOutcome::Duplicate)) => {
            metrics
                .batches_deduplicated_total
                .fetch_add(1, Ordering::Relaxed);
            Ok(StatusCode::ACCEPTED)
        }
        Ok(Err(CommitError::IdempotencyConflict)) => {
            metrics
                .idempotency_conflicts_total
                .fetch_add(1, Ordering::Relaxed);
            Err(ApiError::IdempotencyConflict.response())
        }
        Ok(Err(CommitError::SignatureRequired)) => {
            metrics.auth_failures_total.fetch_add(1, Ordering::Relaxed);
            Err(ApiError::SignatureRequired.response())
        }
        Ok(Err(CommitError::SigningUnavailable)) => {
            metrics.storage_errors_total.fetch_add(1, Ordering::Relaxed);
            Err(ApiError::SigningUnavailable.response())
        }
        Ok(Err(CommitError::InvalidSignature)) => {
            metrics.auth_failures_total.fetch_add(1, Ordering::Relaxed);
            Err(ApiError::InvalidSignature.response())
        }
        Ok(Err(CommitError::Storage)) | Err(_) => {
            metrics.storage_errors_total.fetch_add(1, Ordering::Relaxed);
            Err(ApiError::Unavailable.response())
        }
    }
}

#[derive(Debug, Deserialize)]
struct OperationReceiptLookupQuery {
    correlation_id: String,
    limit: Option<usize>,
}

#[derive(Debug, Serialize)]
struct OperationReceiptLookupResponse {
    receipts: Vec<OperationReceipt>,
}

fn valid_lookup_identifier(value: &str) -> bool {
    validate_correlation_id(value).is_ok()
}

async fn operation_receipts_by_correlation_id(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<OperationReceiptLookupQuery>,
) -> Result<Json<OperationReceiptLookupResponse>, (StatusCode, &'static str)> {
    let tenant_id = authenticate(&state, &headers).map_err(ApiError::response)?;
    let limit = query.limit.unwrap_or(20);
    if !valid_lookup_identifier(&query.correlation_id) || !(1..=50).contains(&limit) {
        return Err(ApiError::BadRequest.response());
    }

    let receipts = if let Some(database_connection) = state.database_connection.clone() {
        let tenant_for_query = tenant_id.clone();
        let correlation_id = query.correlation_id.clone();
        tokio::task::spawn_blocking(move || {
            let connection = database_connection
                .lock()
                .map_err(|_| std::io::Error::other("collector storage connection lock poisoned"))?;
            storage::get_operation_receipts_by_correlation_id(
                &connection,
                &tenant_for_query,
                &correlation_id,
                limit,
            )
        })
        .await
        .map_err(|error| {
            eprintln!("collector correlation receipt lookup task failed: {error}");
            ApiError::Unavailable.response()
        })?
        .map_err(|error| {
            eprintln!("collector correlation receipt lookup failed: {error}");
            ApiError::Unavailable.response()
        })?
    } else if let Some(database_path) = state.database_path.clone() {
        let tenant_for_query = tenant_id.clone();
        let correlation_id = query.correlation_id.clone();
        tokio::task::spawn_blocking(move || {
            storage::read_operation_receipts_by_correlation_id_from_path(
                database_path.as_ref(),
                &tenant_for_query,
                &correlation_id,
                limit,
            )
        })
        .await
        .map_err(|error| {
            eprintln!("collector correlation receipt lookup task failed: {error}");
            ApiError::Unavailable.response()
        })?
        .map_err(|error| {
            eprintln!("collector correlation receipt lookup failed: {error}");
            ApiError::Unavailable.response()
        })?
    } else {
        return Err(ApiError::Unavailable.response());
    };

    Ok(Json(OperationReceiptLookupResponse { receipts }))
}

async fn operation_receipt(
    State(state): State<AppState>,
    Path(operation_id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<OperationReceipt>, (StatusCode, &'static str)> {
    let tenant_id = authenticate(&state, &headers).map_err(ApiError::response)?;
    let database_connection = state.database_connection.clone();
    let database_path = state.database_path.clone();
    if database_connection.is_none() && database_path.is_none() {
        return Err(ApiError::Unavailable.response());
    }
    let result = tokio::task::spawn_blocking(
        move || -> Result<Option<OperationReceipt>, Box<dyn std::error::Error + Send + Sync>> {
            if let Some(database_connection) = database_connection {
                let connection = database_connection.lock().map_err(|_| {
                    std::io::Error::other("collector storage connection lock poisoned")
                })?;
                storage::get_operation_receipt(&connection, &tenant_id, &operation_id)
            } else if let Some(database_path) = database_path {
                storage::read_operation_receipt_from_path(
                    database_path.as_ref(),
                    &tenant_id,
                    &operation_id,
                )
            } else {
                unreachable!("storage availability checked before spawning read")
            }
        },
    )
    .await
    .map_err(|_| ApiError::Unavailable.response())?;

    match result {
        Ok(Some(receipt)) => Ok(Json(receipt)),
        Ok(None) => Err((StatusCode::NOT_FOUND, "not_found")),
        Err(_) => Err(ApiError::Unavailable.response()),
    }
}

async fn metrics(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<MetricsSnapshot>, (StatusCode, &'static str)> {
    let tenant_id = authenticate(&state, &headers).map_err(ApiError::response)?;
    let mut snapshot = state.snapshot(&tenant_id);
    let durable = if let Some(database_connection) = state.database_connection.clone() {
        let tenant_for_query = tenant_id.clone();
        Some(
            tokio::task::spawn_blocking(
                move || -> Result<_, Box<dyn std::error::Error + Send + Sync>> {
                    let connection = database_connection.lock().map_err(|_| {
                        std::io::Error::other("collector storage connection lock poisoned")
                    })?;
                    storage::operation_receipt_metrics(&connection, &tenant_for_query)
                },
            )
            .await
            .map_err(|error| {
                eprintln!("collector durable metrics task failed: {error}");
                ApiError::Unavailable.response()
            })?
            .map_err(|error| {
                eprintln!("collector durable metrics query failed: {error}");
                ApiError::Unavailable.response()
            })?,
        )
    } else if let Some(database_path) = state.database_path.clone() {
        let tenant_for_query = tenant_id.clone();
        Some(
            tokio::task::spawn_blocking(move || {
                operation_receipt_metrics_from_path(database_path.as_ref(), &tenant_for_query)
            })
            .await
            .map_err(|error| {
                eprintln!("collector durable metrics task failed: {error}");
                ApiError::Unavailable.response()
            })?
            .map_err(|error| {
                eprintln!("collector durable metrics query failed: {error}");
                ApiError::Unavailable.response()
            })?,
        )
    } else {
        None
    };
    if let Some(durable) = durable {
        snapshot.operations_total = durable.operations_total;
        snapshot.operations_queued = durable.operations_queued;
        snapshot.operations_attempted = durable.operations_attempted;
        snapshot.operations_accepted = durable.operations_accepted;
        snapshot.operations_delivered = durable.operations_delivered;
        snapshot.operations_failed = durable.operations_failed;
        snapshot.operations_expired = durable.operations_expired;
        snapshot.operation_retries_total = durable.operation_retries_total;
        snapshot.oldest_active_operation_age_seconds = durable.oldest_active_operation_age_seconds;
        snapshot.oldest_queued_age_seconds = durable.oldest_queued_age_seconds;
        snapshot.worker_lag_seconds = durable.worker_lag_seconds;
        snapshot.stuck_operations_total = durable.stuck_operations_total;
    }
    Ok(Json(snapshot))
}

#[derive(Debug, Deserialize)]
struct MetricsHistoryQuery {
    window: Option<String>,
    bucket: Option<String>,
    stuck_after_seconds: Option<u64>,
}

async fn metrics_history(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<MetricsHistoryQuery>,
) -> Result<Json<OperationReceiptHistory>, (StatusCode, &'static str)> {
    let tenant_id = authenticate(&state, &headers).map_err(ApiError::response)?;
    let window = query.window.unwrap_or_else(|| "24h".to_owned());
    let bucket = query.bucket.unwrap_or_else(|| "hour".to_owned());
    let stuck_after_seconds = query
        .stuck_after_seconds
        .unwrap_or(DEFAULT_STUCK_OPERATION_THRESHOLD_SECONDS);
    if !matches!(window.as_str(), "24h" | "7d" | "30d")
        || !matches!(bucket.as_str(), "hour" | "day")
        || !(30..=86_400).contains(&stuck_after_seconds)
    {
        return Err(ApiError::BadRequest.response());
    }

    let history = if let Some(database_connection) = state.database_connection.clone() {
        let tenant_for_query = tenant_id.clone();
        let window_for_query = window.clone();
        let bucket_for_query = bucket.clone();
        tokio::task::spawn_blocking(move || {
            let connection = database_connection
                .lock()
                .map_err(|_| std::io::Error::other("collector storage connection lock poisoned"))?;
            storage::operation_receipt_history(
                &connection,
                &tenant_for_query,
                &window_for_query,
                &bucket_for_query,
                stuck_after_seconds,
            )
        })
        .await
        .map_err(|error| {
            eprintln!("collector durable metrics history task failed: {error}");
            ApiError::Unavailable.response()
        })?
        .map_err(|error| {
            eprintln!("collector durable metrics history query failed: {error}");
            ApiError::Unavailable.response()
        })?
    } else if let Some(database_path) = state.database_path.clone() {
        let tenant_for_query = tenant_id.clone();
        let window = window.clone();
        let bucket = bucket.clone();
        tokio::task::spawn_blocking(move || {
            storage::operation_receipt_history_from_path(
                database_path.as_ref(),
                &tenant_for_query,
                &window,
                &bucket,
                stuck_after_seconds,
            )
        })
        .await
        .map_err(|error| {
            eprintln!("collector durable metrics history task failed: {error}");
            ApiError::Unavailable.response()
        })?
        .map_err(|error| {
            eprintln!("collector durable metrics history query failed: {error}");
            ApiError::Unavailable.response()
        })?
    } else {
        return Err(ApiError::Unavailable.response());
    };

    Ok(Json(history))
}

fn authenticate(state: &AppState, headers: &HeaderMap) -> Result<String, ApiError> {
    let value = headers
        .get(header::AUTHORIZATION)
        .ok_or(ApiError::Unauthorized)?;
    let value = value.to_str().map_err(|_| ApiError::Unauthorized)?;
    let token = value
        .strip_prefix("Bearer ")
        .filter(|token| !token.is_empty())
        .ok_or(ApiError::Unauthorized)?;
    let candidate: [u8; 32] = Sha256::digest(token.as_bytes()).into();
    state
        .credentials
        .iter()
        .find(|(digest, _)| bool::from(candidate.ct_eq(digest)))
        .map(|(_, tenant_id)| tenant_id.clone())
        .ok_or(ApiError::Unauthorized)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::Body,
        http::{HeaderValue, Request},
    };
    use duckdb::params;
    use tower::ServiceExt;

    fn batch() -> String {
        r#"{"schemaVersion":1,"events":[{"schemaVersion":1,"routeIndex":0,"outcome":"success","durationMs":42}]}"#.to_owned()
    }

    fn request(body: String) -> Request<Body> {
        request_with_token(body, "test-secret")
    }

    fn request_with_token(body: String, token: &str) -> Request<Body> {
        Request::builder()
            .method("POST")
            .uri("/v1/telemetry/batches")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::from(body))
            .unwrap()
    }

    #[tokio::test]
    async fn signed_ingestion_fails_closed_when_provider_is_missing() {
        let credentials = vec![TenantCredential {
            tenant_id: "tenant-a".to_owned(),
            token: "test-secret".to_owned(),
        }];
        let (app, _queue) =
            router_with_tenant_credentials_and_limits_and_connection_and_signing(
                &credentials,
                4,
                10.0,
                10.0,
                None,
                None,
                false,
            );
        let request = Request::builder()
            .method("POST")
            .uri("/v1/telemetry/signed-batches")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::AUTHORIZATION, "Bearer test-secret")
            .body(Body::from("{}"))
            .unwrap();

        let response = app.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn same_tenant_old_and_new_tokens_support_rotation_overlap_and_revocation() {
        let credentials = vec![
            TenantCredential {
                tenant_id: "tenant-a".to_owned(),
                token: "old-credential-token-with-32-bytes".to_owned(),
            },
            TenantCredential {
                tenant_id: "tenant-a".to_owned(),
                token: "new-credential-token-with-32-bytes".to_owned(),
            },
        ];
        let (overlap_app, mut queue) = router_with_tenant_credentials(&credentials, 4);
        for token in [
            "old-credential-token-with-32-bytes",
            "new-credential-token-with-32-bytes",
        ] {
            let response = tokio::spawn({
                let app = overlap_app.clone();
                let token = token.to_owned();
                async move {
                    app.oneshot(request_with_token(batch(), &token))
                        .await
                        .unwrap()
                        .status()
                }
            });
            let queued = tokio::time::timeout(std::time::Duration::from_secs(5), queue.recv())
                .await
                .expect("overlap credential request was not queued")
                .unwrap();
            assert_eq!(queued.tenant_id, "tenant-a");
            queued
                .acknowledgement
                .send(Ok(PersistOutcome::Inserted))
                .unwrap();
            assert_eq!(response.await.unwrap(), StatusCode::ACCEPTED);
        }

        let (rotated_app, _queue) = router_with_tenant_credentials(&credentials[1..], 4);
        let revoked = Request::builder()
            .uri("/metrics")
            .header(
                header::AUTHORIZATION,
                "Bearer old-credential-token-with-32-bytes",
            )
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            rotated_app.oneshot(revoked).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }

    #[tokio::test]
    async fn ingest_preserves_valid_w3c_trace_context_and_rejects_invalid_headers() {
        let (app, mut queue) = router("test-secret", 4);
        let traceparent = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
        let tracestate = "congo=t61rcWkgMzE,vendor=level-two-key";
        let request_task = tokio::spawn({
            let app = app.clone();
            async move {
                app.oneshot(
                    Request::builder()
                        .method("POST")
                        .uri("/v1/telemetry/batches")
                        .header(header::CONTENT_TYPE, "application/json")
                        .header(header::AUTHORIZATION, "Bearer test-secret")
                        .header("x-correlation-id", "checkout-request-01")
                        .header("traceparent", traceparent)
                        .header("tracestate", tracestate)
                        .body(Body::from(batch()))
                        .unwrap(),
                )
                .await
                .unwrap()
                .status()
            }
        });
        let queued = tokio::time::timeout(std::time::Duration::from_secs(5), queue.recv())
            .await
            .expect("traced batch was not queued")
            .unwrap();
        assert_eq!(
            queued.correlation_id.as_deref(),
            Some("checkout-request-01")
        );
        assert_eq!(
            queued.trace_context,
            Some(TraceContext {
                traceparent: traceparent.to_owned(),
                tracestate: Some(tracestate.to_owned()),
            })
        );
        queued
            .acknowledgement
            .send(Ok(PersistOutcome::Inserted))
            .unwrap();
        assert_eq!(request_task.await.unwrap(), StatusCode::ACCEPTED);

        let tracestate_without_parent = Request::builder()
            .method("POST")
            .uri("/v1/telemetry/batches")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::AUTHORIZATION, "Bearer test-secret")
            .header("tracestate", "congo=t61rcWkgMzE")
            .body(Body::from(batch()))
            .unwrap();
        assert_eq!(
            app.clone()
                .oneshot(tracestate_without_parent)
                .await
                .unwrap()
                .status(),
            StatusCode::BAD_REQUEST
        );

        let invalid_parent = Request::builder()
            .method("POST")
            .uri("/v1/telemetry/batches")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::AUTHORIZATION, "Bearer test-secret")
            .header("traceparent", "00-invalid")
            .body(Body::from(batch()))
            .unwrap();
        assert_eq!(
            app.clone().oneshot(invalid_parent).await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );

        let invalid_correlation_id = Request::builder()
            .method("POST")
            .uri("/v1/telemetry/batches")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::AUTHORIZATION, "Bearer test-secret")
            .header("x-correlation-id", "invalid correlation id")
            .body(Body::from(batch()))
            .unwrap();
        assert_eq!(
            app.oneshot(invalid_correlation_id).await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
        assert!(queue.try_recv().is_err());
    }

    #[tokio::test]
    async fn ingestion_worker_persists_correlation_and_trace_context_end_to_end() {
        let directory = std::env::temp_dir().join(format!(
            "resilient-delivery-trace-worker-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let database = directory.join("trace-worker.duckdb");
        let connection = Arc::new(Mutex::new(storage::open_store(&database).unwrap()));
        let credentials = [TenantCredential {
            tenant_id: "tenant-trace".to_owned(),
            token: "tenant-trace-secret-token".to_owned(),
        }];
        let (app, mut queue) = router_with_tenant_credentials_and_limits_and_connection(
            &credentials,
            4,
            10.0,
            10.0,
            Some(connection.clone()),
        );
        let traceparent = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
        let tracestate = "congo=t61rcWkgMzE,vendor=level-two-key";
        let request_task = tokio::spawn(async move {
            app.oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/telemetry/batches")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::AUTHORIZATION, "Bearer tenant-trace-secret-token")
                    .header("x-correlation-id", "checkout-request-01")
                    .header("traceparent", traceparent)
                    .header("tracestate", tracestate)
                    .body(Body::from(batch()))
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
        });

        let queued = tokio::time::timeout(std::time::Duration::from_secs(5), queue.recv())
            .await
            .expect("collector did not enqueue the traced batch")
            .unwrap();
        let outcome = {
            let mut connection = connection.lock().unwrap();
            storage::persist_batch_idempotent_with_context_for_tenant(
                &mut connection,
                &queued.tenant_id,
                &queued.batch,
                None,
                queued.correlation_id.as_deref(),
                queued.trace_context.as_ref(),
            )
            .unwrap()
        };
        queued.acknowledgement.send(Ok(outcome)).unwrap();
        assert_eq!(request_task.await.unwrap(), StatusCode::ACCEPTED);

        let stored: (Option<String>, Option<String>, Option<String>) = connection
            .lock()
            .unwrap()
            .query_row(
                "SELECT correlation_id, traceparent, tracestate
                 FROM observations WHERE tenant_id = ? LIMIT 1",
                params!["tenant-trace"],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(
            stored,
            (
                Some("checkout-request-01".to_owned()),
                Some(traceparent.to_owned()),
                Some(tracestate.to_owned())
            )
        );
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn metrics_endpoint_requires_bearer_authentication() {
        let (app, _rx) = router("test-secret", 4);
        let unauthorized = Request::builder()
            .uri("/metrics")
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app.clone().oneshot(unauthorized).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        let authorized = Request::builder()
            .uri("/metrics")
            .header(header::AUTHORIZATION, "Bearer test-secret")
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app.clone().oneshot(authorized).await.unwrap().status(),
            StatusCode::OK
        );
        let history_unauthorized = Request::builder()
            .uri("/metrics/history")
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app.clone()
                .oneshot(history_unauthorized)
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        let invalid_history_query = Request::builder()
            .uri("/metrics/history?window=90d&bucket=hour")
            .header(header::AUTHORIZATION, "Bearer test-secret")
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app.oneshot(invalid_history_query).await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
    }

    #[tokio::test]
    async fn authenticated_requests_use_the_configured_stable_tenant_id() {
        let credentials = vec![TenantCredential {
            tenant_id: "customer-a".to_owned(),
            token: "customer-a-secret".to_owned(),
        }];
        let (app, mut rx) = router_with_tenant_credentials(&credentials, 4);
        let request_task = tokio::spawn(async move {
            app.oneshot(request_with_token(batch(), "customer-a-secret"))
                .await
                .unwrap()
                .status()
        });
        let queued = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
            .await
            .expect("tenant request was not queued")
            .unwrap();
        assert_eq!(queued.tenant_id, "customer-a");
        queued
            .acknowledgement
            .send(Ok(PersistOutcome::Inserted))
            .unwrap();
        assert_eq!(request_task.await.unwrap(), StatusCode::ACCEPTED);
    }

    #[tokio::test]
    async fn metrics_are_scoped_to_the_authenticated_tenant() {
        let tokens = vec!["tenant-a-secret".to_owned(), "tenant-b-secret".to_owned()];
        let (app, mut rx) = router_with_tokens(&tokens, 4);
        let ingest = tokio::spawn({
            let app = app.clone();
            async move {
                app.oneshot(request_with_token(batch(), "tenant-a-secret"))
                    .await
                    .unwrap()
                    .status()
            }
        });
        let queued = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
            .await
            .expect("tenant A batch was not queued")
            .unwrap();
        queued
            .acknowledgement
            .send(Ok(PersistOutcome::Inserted))
            .unwrap();
        assert_eq!(ingest.await.unwrap(), StatusCode::ACCEPTED);

        let metrics_request = |token: &'static str| {
            Request::builder()
                .uri("/metrics")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap()
        };
        let tenant_a = app
            .clone()
            .oneshot(metrics_request("tenant-a-secret"))
            .await
            .unwrap();
        let tenant_a: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(tenant_a.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        let tenant_b = app
            .oneshot(metrics_request("tenant-b-secret"))
            .await
            .unwrap();
        let tenant_b: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(tenant_b.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();

        assert_eq!(tenant_a["batches_committed_total"], 1);
        assert_eq!(tenant_a["events_committed_total"], 1);
        assert_eq!(tenant_b["batches_committed_total"], 0);
        assert_eq!(tenant_b["events_committed_total"], 0);
    }

    #[tokio::test]
    async fn concurrent_authenticated_tenants_persist_isolated_rows_and_receipts() {
        let directory = std::env::temp_dir().join(format!(
            "resilient-delivery-shared-tenant-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let database = directory.join("shared.duckdb");
        let connection = open_store(&database).unwrap();
        let credentials = vec![
            TenantCredential {
                tenant_id: "tenant-a".to_owned(),
                token: "tenant-a-secret".to_owned(),
            },
            TenantCredential {
                tenant_id: "tenant-b".to_owned(),
                token: "tenant-b-secret".to_owned(),
            },
        ];
        let (app, mut rx) = router_with_tenant_credentials(&credentials, 8);
        let worker = tokio::task::spawn_blocking(move || {
            let mut connection = connection;
            while let Some(queued) = rx.blocking_recv() {
                let idempotency = queued
                    .idempotency
                    .as_ref()
                    .map(|(key, digest)| (key.as_str(), digest.as_str()));
                let result = persist_batch_idempotent_for_tenant(
                    &mut connection,
                    &queued.tenant_id,
                    &queued.batch,
                    idempotency,
                );
                let acknowledgement = match result {
                    Ok(outcome) => Ok(outcome),
                    Err(error) if error.downcast_ref::<IdempotencyConflict>().is_some() => {
                        Err(CommitError::IdempotencyConflict)
                    }
                    Err(_) => Err(CommitError::Storage),
                };
                let _ = queued.acknowledgement.send(acknowledgement);
            }
        });

        let request_with_shared_key = |token: &'static str| {
            Request::builder()
                .method("POST")
                .uri("/v1/telemetry/batches")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header("idempotency-key", "shared-key")
                .body(Body::from(batch()))
                .unwrap()
        };
        let tenant_a = tokio::spawn({
            let app = app.clone();
            async move {
                app.oneshot(request_with_shared_key("tenant-a-secret"))
                    .await
                    .unwrap()
                    .status()
            }
        });
        let tenant_b = tokio::spawn({
            let app = app.clone();
            async move {
                app.oneshot(request_with_shared_key("tenant-b-secret"))
                    .await
                    .unwrap()
                    .status()
            }
        });
        assert_eq!(tenant_a.await.unwrap(), StatusCode::ACCEPTED);
        assert_eq!(tenant_b.await.unwrap(), StatusCode::ACCEPTED);

        let replay_a = app
            .clone()
            .oneshot(request_with_shared_key("tenant-a-secret"))
            .await
            .unwrap();
        assert_eq!(replay_a.status(), StatusCode::ACCEPTED);
        drop(app);
        worker.await.unwrap();

        let connection = open_store(&database).unwrap();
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
        let tenant_a_receipts: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM batch_receipts WHERE tenant_id = 'tenant-a' AND idempotency_key = 'tenant-a:shared-key'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let tenant_b_receipts: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM batch_receipts WHERE tenant_id = 'tenant-b' AND idempotency_key = 'tenant-b:shared-key'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tenant_a_rows, 1, "tenant A replay must not duplicate rows");
        assert_eq!(tenant_b_rows, 1);
        assert_eq!(tenant_a_receipts, 1);
        assert_eq!(tenant_b_receipts, 1);
        drop(connection);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn queue_admission_is_bounded_per_tenant_and_metrics_hide_global_load() {
        let credentials = vec![
            TenantCredential {
                tenant_id: "tenant-a".to_owned(),
                token: "tenant-a-secret".to_owned(),
            },
            TenantCredential {
                tenant_id: "tenant-b".to_owned(),
                token: "tenant-b-secret".to_owned(),
            },
        ];
        let (app, mut rx) = router_with_tenant_credentials(&credentials, 3);

        let first_a = tokio::spawn({
            let app = app.clone();
            async move {
                app.oneshot(request_with_token(batch(), "tenant-a-secret"))
                    .await
                    .unwrap()
                    .status()
            }
        });
        let queued_a1 = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
            .await
            .expect("first tenant A batch was not queued")
            .unwrap();

        let second_a = tokio::spawn({
            let app = app.clone();
            async move {
                app.oneshot(request_with_token(batch(), "tenant-a-secret"))
                    .await
                    .unwrap()
                    .status()
            }
        });
        let queued_a2 = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
            .await
            .expect("second tenant A batch was not queued")
            .unwrap();

        assert_eq!(
            app.clone()
                .oneshot(request_with_token(batch(), "tenant-a-secret"))
                .await
                .unwrap()
                .status(),
            StatusCode::SERVICE_UNAVAILABLE,
            "tenant A must not consume tenant B's reserved queue share"
        );

        let tenant_b = tokio::spawn({
            let app = app.clone();
            async move {
                app.oneshot(request_with_token(batch(), "tenant-b-secret"))
                    .await
                    .unwrap()
                    .status()
            }
        });
        let queued_b = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
            .await
            .expect("tenant B must retain queue admission capacity")
            .unwrap();

        let metrics_request = |token: &'static str| {
            Request::builder()
                .uri("/metrics")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap()
        };
        let read_metrics = |response: axum::response::Response| async move {
            serde_json::from_slice::<serde_json::Value>(
                &axum::body::to_bytes(response.into_body(), usize::MAX)
                    .await
                    .unwrap(),
            )
            .unwrap()
        };
        let metrics_a = read_metrics(
            app.clone()
                .oneshot(metrics_request("tenant-a-secret"))
                .await
                .unwrap(),
        )
        .await;
        let metrics_b = read_metrics(
            app.oneshot(metrics_request("tenant-b-secret"))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(metrics_a["queue_capacity"], 2);
        assert_eq!(metrics_a["queue_available"], 0);
        assert_eq!(metrics_b["queue_capacity"], 2);
        assert_eq!(metrics_b["queue_available"], 1);

        let QueuedBatch {
            acknowledgement: ack_a1,
            ..
        } = queued_a1;
        let QueuedBatch {
            acknowledgement: ack_a2,
            ..
        } = queued_a2;
        let QueuedBatch {
            acknowledgement: ack_b,
            ..
        } = queued_b;
        ack_a1.send(Ok(PersistOutcome::Inserted)).unwrap();
        ack_a2.send(Ok(PersistOutcome::Inserted)).unwrap();
        ack_b.send(Ok(PersistOutcome::Inserted)).unwrap();

        assert_eq!(first_a.await.unwrap(), StatusCode::ACCEPTED);
        assert_eq!(second_a.await.unwrap(), StatusCode::ACCEPTED);
        assert_eq!(tenant_b.await.unwrap(), StatusCode::ACCEPTED);
    }

    #[tokio::test]
    async fn rejects_missing_or_invalid_credentials() {
        let (app, _rx) = router("test-secret", 4);
        let missing = Request::builder()
            .method("POST")
            .uri("/v1/telemetry/batches")
            .body(Body::from(batch()))
            .unwrap();
        assert_eq!(
            app.clone().oneshot(missing).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        let wrong = Request::builder()
            .method("POST")
            .uri("/v1/telemetry/batches")
            .header(header::AUTHORIZATION, "Bearer wrong")
            .body(Body::from(batch()))
            .unwrap();
        assert_eq!(
            app.oneshot(wrong).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }

    #[tokio::test]
    async fn acknowledges_only_after_storage_worker_commits() {
        let (app, mut rx) = router("test-secret", 4);
        // Tower's oneshot future is lazy: it must be polled before the handler
        // can enqueue a batch. Run it as a task while the test worker receives
        // and acknowledges the queued item.
        let request =
            tokio::spawn(async move { app.oneshot(request(batch())).await.unwrap().status() });
        let queued = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
            .await
            .expect("request was not enqueued within five seconds")
            .expect("collector queue closed before receiving the request");
        assert_eq!(queued.batch.events.len(), 1);
        queued
            .acknowledgement
            .send(Ok(PersistOutcome::Inserted))
            .unwrap();
        assert_eq!(request.await.unwrap(), StatusCode::ACCEPTED);
    }

    #[tokio::test]
    async fn rejects_unknown_fields_and_invalid_values() {
        let (app, _rx) = router("test-secret", 4);
        let unknown = r#"{"schemaVersion":1,"events":[],"ip":"203.0.113.1"}"#;
        assert_eq!(
            app.clone()
                .oneshot(request(unknown.into()))
                .await
                .unwrap()
                .status(),
            StatusCode::BAD_REQUEST
        );
        let invalid = r#"{"schemaVersion":1,"events":[{"schemaVersion":1,"routeIndex":32,"outcome":"success","durationMs":1}]}"#;
        assert_eq!(
            app.oneshot(request(invalid.into())).await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
    }

    #[tokio::test]
    async fn idempotency_keys_are_scoped_to_authenticated_tenant() {
        let tokens = vec!["tenant-a-secret".to_owned(), "tenant-b-secret".to_owned()];
        let (app, mut rx) = router_with_tokens(&tokens, 4);

        let mut first_request = request_with_token(batch(), "tenant-a-secret");
        first_request.headers_mut().insert(
            "idempotency-key",
            HeaderValue::from_static("shared-client-key"),
        );
        let first = tokio::spawn({
            let app = app.clone();
            async move { app.oneshot(first_request).await.unwrap().status() }
        });
        let first_queued = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
            .await
            .expect("tenant A request was not queued")
            .unwrap();
        let first_key = first_queued.idempotency.as_ref().unwrap().0.clone();
        first_queued
            .acknowledgement
            .send(Ok(PersistOutcome::Inserted))
            .unwrap();
        assert_eq!(first.await.unwrap(), StatusCode::ACCEPTED);

        let mut second_request = request_with_token(batch(), "tenant-b-secret");
        second_request.headers_mut().insert(
            "idempotency-key",
            HeaderValue::from_static("shared-client-key"),
        );
        let second = tokio::spawn({
            let app = app.clone();
            async move { app.oneshot(second_request).await.unwrap().status() }
        });
        let second_queued = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
            .await
            .expect("tenant B request was not queued")
            .unwrap();
        let second_key = second_queued.idempotency.as_ref().unwrap().0.clone();
        second_queued
            .acknowledgement
            .send(Ok(PersistOutcome::Inserted))
            .unwrap();
        assert_eq!(second.await.unwrap(), StatusCode::ACCEPTED);
        assert_ne!(first_key, second_key);
    }

    #[tokio::test]
    async fn bearer_tenants_have_independent_rate_limit_buckets() {
        let tokens = vec!["tenant-a-secret".to_owned(), "tenant-b-secret".to_owned()];
        let (app, mut rx) = router_with_tokens(&tokens, 40);
        for _ in 0..30 {
            let request_task = tokio::spawn({
                let app = app.clone();
                async move {
                    app.oneshot(request_with_token(batch(), "tenant-a-secret"))
                        .await
                        .unwrap()
                        .status()
                }
            });
            let queued = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
                .await
                .expect("tenant A rate-limit request was not queued")
                .unwrap();
            queued
                .acknowledgement
                .send(Ok(PersistOutcome::Inserted))
                .unwrap();
            assert_eq!(request_task.await.unwrap(), StatusCode::ACCEPTED);
        }
        let tenant_b = tokio::spawn({
            let app = app.clone();
            async move {
                app.oneshot(request_with_token(batch(), "tenant-b-secret"))
                    .await
                    .unwrap()
                    .status()
            }
        });
        let queued = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
            .await
            .expect("tenant B request was not queued")
            .unwrap();
        queued
            .acknowledgement
            .send(Ok(PersistOutcome::Inserted))
            .unwrap();
        assert_eq!(tenant_b.await.unwrap(), StatusCode::ACCEPTED);
    }

    #[tokio::test]
    async fn applies_backpressure_when_queue_is_full() {
        let (app, mut rx) = router("test-secret", 1);
        let first_app = app.clone();
        let first =
            tokio::spawn(
                async move { first_app.oneshot(request(batch())).await.unwrap().status() },
            );
        let first_queued = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
            .await
            .expect("first request was not queued within five seconds")
            .expect("collector queue closed before first request");

        let second_app = app.clone();
        let second =
            tokio::spawn(
                async move { second_app.oneshot(request(batch())).await.unwrap().status() },
            );
        // Keep the queued request in the bounded channel while checking that
        // the second producer has filled it. Bound this synchronization so a
        // scheduling regression cannot hang the entire collector test suite.
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while rx.is_empty() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("second request was not queued within five seconds");

        assert_eq!(
            tokio::time::timeout(
                std::time::Duration::from_secs(5),
                app.oneshot(request(batch()))
            )
            .await
            .expect("backpressure response timed out")
            .unwrap()
            .status(),
            StatusCode::SERVICE_UNAVAILABLE
        );

        let second_queued = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
            .await
            .expect("second queued request was not received within five seconds")
            .expect("collector queue closed before second request");
        first_queued
            .acknowledgement
            .send(Ok(PersistOutcome::Inserted))
            .unwrap();
        second_queued
            .acknowledgement
            .send(Ok(PersistOutcome::Inserted))
            .unwrap();
        assert_eq!(
            tokio::time::timeout(std::time::Duration::from_secs(5), first)
                .await
                .expect("first ingestion task did not finish")
                .unwrap(),
            StatusCode::ACCEPTED
        );
        assert_eq!(
            tokio::time::timeout(std::time::Duration::from_secs(5), second)
                .await
                .expect("second ingestion task did not finish")
                .unwrap(),
            StatusCode::ACCEPTED
        );
    }

    #[tokio::test]
    async fn rejects_oversized_request_bodies() {
        let (app, _rx) = router("test-secret", 4);
        let body = " ".repeat(MAX_BODY_BYTES + 1);
        assert_eq!(
            app.oneshot(request(body)).await.unwrap().status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );
    }

    #[tokio::test]
    async fn enforces_per_tenant_rate_limit() {
        let (app, mut rx) = router("test-secret", 40);
        for _ in 0..30 {
            // Spawn the lazy Tower future before waiting for the worker queue.
            let request_task = tokio::spawn({
                let app = app.clone();
                async move { app.oneshot(request(batch())).await.unwrap().status() }
            });
            let queued = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
                .await
                .expect("rate-limit request was not enqueued")
                .expect("collector queue closed");
            queued
                .acknowledgement
                .send(Ok(PersistOutcome::Inserted))
                .unwrap();
            assert_eq!(request_task.await.unwrap(), StatusCode::ACCEPTED);
        }
        assert_eq!(
            app.oneshot(request(batch())).await.unwrap().status(),
            StatusCode::TOO_MANY_REQUESTS
        );
    }

    #[tokio::test]
    async fn rejects_batches_larger_than_contract_limit() {
        let (app, _rx) = router("test-secret", 4);
        let events = (0..=MAX_BATCH_EVENTS)
            .map(|_| r#"{"schemaVersion":1,"routeIndex":0,"outcome":"success","durationMs":1}"#)
            .collect::<Vec<_>>()
            .join(",");
        let body = format!(r#"{{"schemaVersion":1,"events":[{events}]}}"#);
        assert_eq!(
            app.oneshot(request(body)).await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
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

    #[tokio::test]
    async fn shared_database_connection_serves_authenticated_receipt_and_metrics_reads() {
        let directory = std::env::temp_dir().join(format!(
            "resilient-delivery-shared-read-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let database = directory.join("collector.duckdb");
        let connection = Arc::new(Mutex::new(open_store(&database).unwrap()));
        {
            let mut writer = connection.lock().unwrap();
            append_operation_receipt(
                &mut writer,
                "tenant-a",
                &sample_operation_receipt("tenant-a", "op-shared-read"),
            )
            .unwrap();
        }

        let token = "tenant-a-secret-token-for-shared-read-tests";
        let token_b = "tenant-b-secret-token-for-shared-read-tests";
        let credentials = vec![
            TenantCredential {
                tenant_id: "tenant-a".to_owned(),
                token: token.to_owned(),
            },
            TenantCredential {
                tenant_id: "tenant-b".to_owned(),
                token: token_b.to_owned(),
            },
        ];
        let (app, _rx) = router_with_tenant_credentials_and_limits_and_connection(
            &credentials,
            4,
            RATE_CAPACITY,
            RATE_PER_SECOND,
            Some(connection.clone()),
        );

        let receipt = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/v1/operations/op-shared-read")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(receipt.status(), StatusCode::OK);
        let receipt: OperationReceipt = serde_json::from_slice(
            &axum::body::to_bytes(receipt.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(receipt.operation_id, "op-shared-read");
        assert_eq!(receipt.tenant_id, "tenant-a");

        // A newly committed receipt must be visible to the very next durable
        // metrics read. Repeat reads to catch connection-clone/catalog races.
        {
            let mut writer = connection.lock().unwrap();
            append_operation_receipt(
                &mut writer,
                "tenant-a",
                &sample_operation_receipt("tenant-a", "op-after-read"),
            )
            .unwrap();
        }

        for _ in 0..5 {
            let metrics = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri("/metrics")
                        .header(header::AUTHORIZATION, format!("Bearer {token}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(metrics.status(), StatusCode::OK);
            let metrics: serde_json::Value = serde_json::from_slice(
                &axum::body::to_bytes(metrics.into_body(), usize::MAX)
                    .await
                    .unwrap(),
            )
            .unwrap();
            assert_eq!(metrics["operations_total"], 2);
            assert_eq!(metrics["operations_queued"], 2);
            assert!(metrics["oldest_queued_age_seconds"].as_u64().unwrap() > 0);
            assert_eq!(metrics["stuck_operations_total"], 2);
        }

        let history = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/metrics/history?window=24h&bucket=hour&stuck_after_seconds=300")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(history.status(), StatusCode::OK);
        let history_bytes = axum::body::to_bytes(history.into_body(), usize::MAX)
            .await
            .unwrap();
        let history_json: serde_json::Value = serde_json::from_slice(&history_bytes).unwrap();
        assert_eq!(history_json["series"][0]["operations_created"], 2);
        assert_eq!(history_json["stuck_operations_total"], 2);
        let history_text = String::from_utf8(history_bytes.to_vec()).unwrap();
        assert!(!history_text.contains("operation_id"));
        assert!(!history_text.contains("payload"));

        let other_tenant_history = app
            .oneshot(
                Request::builder()
                    .uri("/metrics/history?window=24h&bucket=hour")
                    .header(header::AUTHORIZATION, format!("Bearer {token_b}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(other_tenant_history.status(), StatusCode::OK);
        let other_tenant_history: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(other_tenant_history.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(other_tenant_history["series"].as_array().unwrap().len(), 0);
        assert_eq!(other_tenant_history["stuck_operations_total"], 0);

        drop(connection);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn operation_receipt_lookup_is_authenticated_and_tenant_scoped() {
        let directory = std::env::temp_dir().join(format!(
            "resilient-delivery-operation-api-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let database = directory.join("collector.duckdb");
        let mut connection = open_store(&database).unwrap();
        append_operation_receipt(
            &mut connection,
            "tenant-a",
            &sample_operation_receipt("tenant-a", "op-shared"),
        )
        .unwrap();
        append_operation_receipt(
            &mut connection,
            "tenant-b",
            &sample_operation_receipt("tenant-b", "op-shared"),
        )
        .unwrap();
        append_operation_receipt(
            &mut connection,
            "tenant-a",
            &sample_operation_receipt("tenant-a", "only-a"),
        )
        .unwrap();
        drop(connection);

        let tenant_a_token = "tenant-a-secret-token-for-tests-0001";
        let tenant_b_token = "tenant-b-secret-token-for-tests-0001";
        let credentials = vec![
            TenantCredential {
                tenant_id: "tenant-a".to_owned(),
                token: tenant_a_token.to_owned(),
            },
            TenantCredential {
                tenant_id: "tenant-b".to_owned(),
                token: tenant_b_token.to_owned(),
            },
        ];
        let (app, _rx) = router_with_tenant_credentials_and_limits_and_store(
            &credentials,
            4,
            RATE_CAPACITY,
            RATE_PER_SECOND,
            Some(database.clone()),
        );
        let lookup = |token: Option<&'static str>, operation_id: &'static str| {
            let mut builder = Request::builder()
                .method("GET")
                .uri(format!("/v1/operations/{operation_id}"));
            if let Some(token) = token {
                builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
            }
            builder.body(Body::empty()).unwrap()
        };

        let tenant_a = app
            .clone()
            .oneshot(lookup(Some(tenant_a_token), "op-shared"))
            .await
            .unwrap();
        assert_eq!(tenant_a.status(), StatusCode::OK);
        let tenant_a: OperationReceipt = serde_json::from_slice(
            &axum::body::to_bytes(tenant_a.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(tenant_a.tenant_id, "tenant-a");
        assert_eq!(
            tenant_a.tracestate.as_deref(),
            Some("congo=t61rcWkgMzE,vendor=level-two-key")
        );

        let tenant_b = app
            .clone()
            .oneshot(lookup(Some(tenant_b_token), "op-shared"))
            .await
            .unwrap();
        assert_eq!(tenant_b.status(), StatusCode::OK);
        let tenant_b: OperationReceipt = serde_json::from_slice(
            &axum::body::to_bytes(tenant_b.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(tenant_b.tenant_id, "tenant-b");
        assert_eq!(
            tenant_b.tracestate.as_deref(),
            Some("congo=t61rcWkgMzE,vendor=level-two-key")
        );

        let correlation_lookup =
            |token: Option<&'static str>, correlation_id: &'static str, limit: usize| {
                let mut builder = Request::builder().method("GET").uri(format!(
                    "/v1/operations?correlation_id={correlation_id}&limit={limit}"
                ));
                if let Some(token) = token {
                    builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
                }
                builder.body(Body::empty()).unwrap()
            };

        let tenant_a_correlations = app
            .clone()
            .oneshot(correlation_lookup(
                Some(tenant_a_token),
                "checkout-request-01",
                20,
            ))
            .await
            .unwrap();
        assert_eq!(tenant_a_correlations.status(), StatusCode::OK);
        let tenant_a_correlations: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(tenant_a_correlations.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        let tenant_a_receipts = tenant_a_correlations["receipts"].as_array().unwrap();
        assert_eq!(tenant_a_receipts.len(), 2);
        assert!(tenant_a_receipts
            .iter()
            .all(|receipt| receipt["tenant_id"] == "tenant-a"));

        let tenant_b_correlations = app
            .clone()
            .oneshot(correlation_lookup(
                Some(tenant_b_token),
                "checkout-request-01",
                20,
            ))
            .await
            .unwrap();
        assert_eq!(tenant_b_correlations.status(), StatusCode::OK);
        let tenant_b_correlations: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(tenant_b_correlations.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        let tenant_b_receipts = tenant_b_correlations["receipts"].as_array().unwrap();
        assert_eq!(tenant_b_receipts.len(), 1);
        assert_eq!(tenant_b_receipts[0]["tenant_id"], "tenant-b");

        let unauthenticated_correlation = app
            .clone()
            .oneshot(correlation_lookup(None, "checkout-request-01", 20))
            .await
            .unwrap();
        assert_eq!(
            unauthenticated_correlation.status(),
            StatusCode::UNAUTHORIZED
        );
        let excessive_limit = app
            .clone()
            .oneshot(correlation_lookup(
                Some(tenant_a_token),
                "checkout-request-01",
                51,
            ))
            .await
            .unwrap();
        assert_eq!(excessive_limit.status(), StatusCode::BAD_REQUEST);

        let cross_tenant = app
            .clone()
            .oneshot(lookup(Some(tenant_b_token), "only-a"))
            .await
            .unwrap();
        let missing = app
            .clone()
            .oneshot(lookup(Some(tenant_b_token), "does-not-exist"))
            .await
            .unwrap();
        assert_eq!(cross_tenant.status(), StatusCode::NOT_FOUND);
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        let cross_body = axum::body::to_bytes(cross_tenant.into_body(), usize::MAX)
            .await
            .unwrap();
        let missing_body = axum::body::to_bytes(missing.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(cross_body, missing_body);

        let unauthorized = app
            .clone()
            .oneshot(lookup(None, "op-shared"))
            .await
            .unwrap();
        assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);

        let (without_store, _rx) = router_with_tenant_credentials(
            &[TenantCredential {
                tenant_id: "tenant-a".to_owned(),
                token: tenant_a_token.to_owned(),
            }],
            4,
        );
        let unavailable = without_store
            .oneshot(lookup(Some(tenant_a_token), "op-shared"))
            .await
            .unwrap();
        assert_eq!(unavailable.status(), StatusCode::SERVICE_UNAVAILABLE);

        std::fs::remove_dir_all(directory).unwrap();
    }
}

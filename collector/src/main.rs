use resilient_delivery_collector::{
    export_parquet_for_tenant, open_store, persist_batch_idempotent_with_context_for_tenant,
    prune_retention_for_tenant,
    router_with_tenant_credentials_and_limits_and_connection_and_signing, CommitError,
    IdempotencyConflict, SigningKeyConfig, StaticKeyring, TenantCredential,
    VaultTransitKeyConfig, VaultTransitKeyProvider, VerificationKeyProvider,
    DEFAULT_QUEUE_CAPACITY,
};
use std::{
    collections::HashSet,
    env,
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{net::TcpListener, signal, task};

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        if let Ok(mut terminate) = signal::unix::signal(signal::unix::SignalKind::terminate()) {
            tokio::select! {
                _ = signal::ctrl_c() => {},
                _ = terminate.recv() => {},
            }
            return;
        }
    }
    let _ = signal::ctrl_c().await;
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let tenant_credentials_json = env::var("COLLECTOR_TENANT_CREDENTIALS").unwrap_or_default();
    let credentials: Vec<TenantCredential> = if !tenant_credentials_json.trim().is_empty() {
        serde_json::from_str(&tenant_credentials_json).map_err(|_| {
            "COLLECTOR_TENANT_CREDENTIALS must be a JSON array of {tenant_id, token} objects"
        })?
    } else {
        let tenant_tokens = env::var("COLLECTOR_TENANT_TOKENS").unwrap_or_default();
        let tokens: Vec<String> = if tenant_tokens.trim().is_empty() {
            vec![env::var("COLLECTOR_BEARER_TOKEN").map_err(|_| {
                "COLLECTOR_BEARER_TOKEN, COLLECTOR_TENANT_TOKENS, or COLLECTOR_TENANT_CREDENTIALS must be configured"
            })?]
        } else {
            serde_json::from_str(&tenant_tokens).map_err(|_| {
                "COLLECTOR_TENANT_TOKENS must be a JSON array of bearer-token strings"
            })?
        };
        tokens
            .into_iter()
            .enumerate()
            .map(|(index, token)| TenantCredential {
                tenant_id: if index == 0 {
                    "legacy".to_owned()
                } else {
                    format!("tenant-{index}")
                },
                token,
            })
            .collect()
    };
    if credentials.is_empty()
        || credentials
            .iter()
            .any(|credential| credential.token.len() < 32)
    {
        return Err(
            "Configure at least one tenant credential; every token must contain at least 32 characters"
                .into(),
        );
    }
    // Shared-storage mode remains fail-closed until all tenant-scoped queue,
    // administrative, recovery, and adversarial isolation gates are complete.
    // Multiple credentials for the same stable tenant are allowed only to
    // support an explicit old/new token overlap during credential rotation.
    let configured_tenants = credentials
        .iter()
        .map(|credential| credential.tenant_id.as_str())
        .collect::<HashSet<_>>();
    if configured_tenants.len() != 1 {
        return Err(
            "Shared-storage multi-tenant mode is disabled: configure credentials for exactly one stable tenant per collector and storage volume"
                .into(),
        );
    }
    let tenant_id = credentials[0].tenant_id.clone();

    let address: SocketAddr = env::var("COLLECTOR_BIND")
        .unwrap_or_else(|_| "127.0.0.1:8080".to_owned())
        .parse()?;

    let require_signed_envelopes = match env::var("COLLECTOR_REQUIRE_SIGNED_ENVELOPES") {
        Ok(value) => match value.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => true,
            "false" | "0" | "no" => false,
            _ => return Err("COLLECTOR_REQUIRE_SIGNED_ENVELOPES must be true or false".into()),
        },
        Err(_) => false,
    };
    let provider_kind =
        env::var("COLLECTOR_SIGNING_KEY_PROVIDER").unwrap_or_else(|_| "static".to_owned());
    let (signing_key_provider, has_active_key): (
        Option<Arc<dyn VerificationKeyProvider>>,
        bool,
    ) = match provider_kind.as_str() {
        "static" => {
            let signing_keys_json =
                env::var("COLLECTOR_SIGNING_KEYS").unwrap_or_else(|_| "[]".to_owned());
            let signing_key_configs: Vec<SigningKeyConfig> =
                serde_json::from_str(&signing_keys_json).map_err(|_| {
                    "COLLECTOR_SIGNING_KEYS must be a JSON array of {keyId, tenantId, algorithm, publicKey, revoked?} objects"
                })?;
            let signing_keyring = StaticKeyring::from_configs(signing_key_configs)?;
            let has_active = signing_keyring.has_active_key_for_tenant(&tenant_id);
            let provider = if signing_keyring.is_empty() {
                None
            } else {
                Some(Arc::new(signing_keyring) as Arc<dyn VerificationKeyProvider>)
            };
            (provider, has_active)
        }
        "vault_transit" => {
            let static_keys =
                env::var("COLLECTOR_SIGNING_KEYS").unwrap_or_else(|_| "[]".to_owned());
            if !static_keys.trim().is_empty() && static_keys.trim() != "[]" {
                return Err(
                    "COLLECTOR_SIGNING_KEYS must be empty when COLLECTOR_SIGNING_KEY_PROVIDER=vault_transit"
                        .into(),
                );
            }
            let vault_address = env::var("VAULT_ADDR")
                .map_err(|_| "VAULT_ADDR is required for the Vault Transit provider")?;
            let vault_token = env::var("VAULT_TOKEN")
                .map_err(|_| "VAULT_TOKEN is required for the Vault Transit provider")?;
            let vault_mount =
                env::var("COLLECTOR_VAULT_TRANSIT_MOUNT").unwrap_or_else(|_| "transit".to_owned());
            let vault_keys_json = env::var("COLLECTOR_VAULT_TRANSIT_KEYS")
                .map_err(|_| "COLLECTOR_VAULT_TRANSIT_KEYS is required for the Vault Transit provider")?;
            let vault_keys: Vec<VaultTransitKeyConfig> =
                serde_json::from_str(&vault_keys_json).map_err(|_| {
                    "COLLECTOR_VAULT_TRANSIT_KEYS must be a JSON array of keyId, tenantId, keyName, keyVersion, active, and revoked records"
                })?;
            let provider = VaultTransitKeyProvider::new(
                vault_address,
                vault_mount,
                vault_token,
                vault_keys,
            )?;
            let has_active = if require_signed_envelopes {
                provider.has_active_key_for_tenant(&tenant_id)?
            } else {
                false
            };
            (
                Some(Arc::new(provider) as Arc<dyn VerificationKeyProvider>),
                has_active,
            )
        }
        _ => {
            return Err(
                "COLLECTOR_SIGNING_KEY_PROVIDER must be static or vault_transit".into(),
            )
        }
    };
    if require_signed_envelopes && !has_active_key {
        return Err(
            "COLLECTOR_REQUIRE_SIGNED_ENVELOPES=true requires an active signing key for the configured tenant"
                .into(),
        );
    }

    let database_path = PathBuf::from(
        env::var("COLLECTOR_DATABASE_PATH").unwrap_or_else(|_| "data/collector.duckdb".to_owned()),
    );
    let parquet_path = PathBuf::from(
        env::var("COLLECTOR_PARQUET_PATH").unwrap_or_else(|_| "data/telemetry.parquet".to_owned()),
    );

    let retention_days: u32 = env::var("COLLECTOR_RETENTION_DAYS")
        .unwrap_or_else(|_| "0".to_owned())
        .parse()
        .map_err(|_| "COLLECTOR_RETENTION_DAYS must be an integer")?;
    if retention_days > 36_500 {
        return Err("COLLECTOR_RETENTION_DAYS must not exceed 36500".into());
    }

    // Open and initialize durable storage before accepting traffic.
    let mut connection = open_store(&database_path)?;
    if retention_days > 0 {
        prune_retention_for_tenant(&mut connection, tenant_id.as_str(), retention_days)?;
    }
    let connection = Arc::new(Mutex::new(connection));
    let rate_capacity: f64 = env::var("COLLECTOR_RATE_CAPACITY")
        .unwrap_or_else(|_| "30".into())
        .parse()
        .map_err(|_| "COLLECTOR_RATE_CAPACITY must be numeric")?;
    let rate_per_second: f64 = env::var("COLLECTOR_RATE_PER_SECOND")
        .unwrap_or_else(|_| "2".into())
        .parse()
        .map_err(|_| "COLLECTOR_RATE_PER_SECOND must be numeric")?;
    if !rate_capacity.is_finite()
        || !(1.0..=1_000_000.0).contains(&rate_capacity)
        || !rate_per_second.is_finite()
        || !(0.01..=1_000_000.0).contains(&rate_per_second)
    {
        return Err("Collector rate limits are outside their supported range".into());
    }
    let (app, mut queue) = router_with_tenant_credentials_and_limits_and_connection_and_signing(
        &credentials,
        DEFAULT_QUEUE_CAPACITY,
        rate_capacity,
        rate_per_second,
        Some(Arc::clone(&connection)),
        signing_key_provider,
        require_signed_envelopes,
    );
    let storage_connection = Arc::clone(&connection);
    let consumer = task::spawn_blocking(move || {
        let mut last_retention = Instant::now();
        while let Some(queued) = queue.blocking_recv() {
            if retention_days > 0 && last_retention.elapsed() >= Duration::from_secs(3600) {
                let mut connection = storage_connection
                    .lock()
                    .expect("collector storage connection lock poisoned");
                if prune_retention_for_tenant(&mut connection, tenant_id.as_str(), retention_days)
                    .is_err()
                {
                    eprintln!("collector retention maintenance failed");
                }
                last_retention = Instant::now();
            }
            let idempotency = queued
                .idempotency
                .as_ref()
                .map(|(key, digest)| (key.as_str(), digest.as_str()));
            let result = {
                let mut connection = storage_connection
                    .lock()
                    .expect("collector storage connection lock poisoned");
                persist_batch_idempotent_with_context_for_tenant(
                    &mut connection,
                    &queued.tenant_id,
                    &queued.batch,
                    idempotency,
                    queued.correlation_id.as_deref(),
                    queued.trace_context.as_ref(),
                )
            };
            let acknowledgement = match result {
                Ok(outcome) => Ok(outcome),
                Err(error) if error.downcast_ref::<IdempotencyConflict>().is_some() => {
                    Err(CommitError::IdempotencyConflict)
                }
                Err(_) => {
                    eprintln!("collector storage transaction failed");
                    Err(CommitError::Storage)
                }
            };
            let _ = queued.acknowledgement.send(acknowledgement);
        }
        if retention_days > 0 {
            let mut connection = storage_connection
                .lock()
                .expect("collector storage connection lock poisoned");
            prune_retention_for_tenant(&mut connection, tenant_id.as_str(), retention_days)?;
        }
        let connection = storage_connection
            .lock()
            .expect("collector storage connection lock poisoned");
        export_parquet_for_tenant(&connection, tenant_id.as_str(), &parquet_path)?;
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    });

    let listener = TcpListener::bind(address).await?;
    eprintln!("collector listening on {}", listener.local_addr()?);
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    // The server drops its sender on shutdown. The worker drains accepted batches,
    // then publishes a Parquet snapshot before it exits.
    consumer.await??;
    Ok(())
}

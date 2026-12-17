use resilient_delivery_collector::{
    export_parquet_for_tenant, open_store, persist_batch_idempotent_for_tenant, prune_retention_for_tenant,
    router_with_tokens_and_limits, CommitError, IdempotencyConflict, DEFAULT_QUEUE_CAPACITY,
};
use std::{
    env,
    net::SocketAddr,
    path::PathBuf,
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
    let tenant_tokens = env::var("COLLECTOR_TENANT_TOKENS").unwrap_or_default();
    let tokens: Vec<String> = if tenant_tokens.trim().is_empty() {
        vec![env::var("COLLECTOR_BEARER_TOKEN")
            .map_err(|_| "COLLECTOR_BEARER_TOKEN or COLLECTOR_TENANT_TOKENS must be configured")?]
    } else {
        serde_json::from_str(&tenant_tokens)
            .map_err(|_| "COLLECTOR_TENANT_TOKENS must be a JSON array of bearer-token strings")?
    };
    if tokens.is_empty() || tokens.iter().any(|token| token.len() < 32) {
        return Err(
            "Configure at least one bearer token; every token must contain at least 32 characters"
                .into(),
        );
    }
    if tokens.len() != 1 {
        return Err(
            "Shared-storage multi-tenant mode is disabled: run one collector and storage volume per tenant"
                .into(),
        );
    }
    if tokens
        .iter()
        .collect::<std::collections::HashSet<_>>()
        .len()
        != tokens.len()
    {
        return Err("COLLECTOR_TENANT_TOKENS must not contain duplicate tokens".into());
    }

    let address: SocketAddr = env::var("COLLECTOR_BIND")
        .unwrap_or_else(|_| "127.0.0.1:8080".to_owned())
        .parse()?;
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
        prune_retention_for_tenant(&mut connection, "legacy", retention_days)?;
    }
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
    let (app, mut queue) = router_with_tokens_and_limits(
        &tokens,
        DEFAULT_QUEUE_CAPACITY,
        rate_capacity,
        rate_per_second,
    );
    let consumer = task::spawn_blocking(move || {
        let mut connection = connection;
        let mut last_retention = Instant::now();
        while let Some(queued) = queue.blocking_recv() {
            if retention_days > 0 && last_retention.elapsed() >= Duration::from_secs(3600) {
                if prune_retention_for_tenant(&mut connection, "legacy", retention_days).is_err() {
                    eprintln!("collector retention maintenance failed");
                }
                last_retention = Instant::now();
            }
            let idempotency = queued
                .idempotency
                .as_ref()
                .map(|(key, digest)| (key.as_str(), digest.as_str()));
            let result = persist_batch_idempotent_for_tenant(&mut connection, &queued.tenant_id, &queued.batch, idempotency);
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
            prune_retention_for_tenant(&mut connection, "legacy", retention_days)?;
        }
        export_parquet_for_tenant(&connection, "legacy", &parquet_path)?;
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

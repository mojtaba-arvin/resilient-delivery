use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use duckdb::Connection;
use http_body_util::BodyExt;
use resilient_delivery_collector::{
    persist_batch_idempotent_for_tenant, router_with_tenant_credentials_and_limits,
    CommitError, IdempotencyConflict, TenantCredential,
};
use std::time::Duration;
use tower::ServiceExt;

const TOKEN: &str = "tenant-a-storage-failure-test-token";

fn batch_request() -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri("/v1/telemetry/batches")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            r#"{"schemaVersion":1,"events":[{"schemaVersion":1,"routeIndex":0,"outcome":"success","durationMs":10}]}"#,
        ))
        .unwrap()
}

fn metrics_request() -> Request<Body> {
    Request::builder()
        .method("GET")
        .uri("/metrics")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .body(Body::empty())
        .unwrap()
}

#[tokio::test]
async fn storage_failure_returns_unavailable_and_increments_tenant_metric() {
    let credentials = [TenantCredential {
        tenant_id: "tenant-a".to_owned(),
        token: TOKEN.to_owned(),
    }];
    let (app, mut queue) =
        router_with_tenant_credentials_and_limits(&credentials, 2, 30.0, 2.0);

    let request = tokio::spawn({
        let app = app.clone();
        async move { app.oneshot(batch_request()).await.unwrap() }
    });

    let storage_worker = tokio::spawn(async move {
        let queued = tokio::time::timeout(Duration::from_secs(5), queue.recv())
            .await
            .expect("collector did not enqueue the request")
            .expect("collector queue closed before receiving the request");

        // An uninitialized DuckDB connection deterministically represents a
        // storage worker whose durable schema is unavailable. Exercise the
        // same persistence function used by the production worker.
        let mut connection = Connection::open_in_memory().unwrap();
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

        let commit_error = match result {
            Ok(_) => panic!("uninitialized storage unexpectedly accepted the batch"),
            Err(error) if error.downcast_ref::<IdempotencyConflict>().is_some() => {
                CommitError::IdempotencyConflict
            }
            Err(_) => CommitError::Storage,
        };
        assert_eq!(commit_error, CommitError::Storage);
        queued
            .acknowledgement
            .send(Err(commit_error))
            .expect("request handler dropped its storage acknowledgement");
    });

    let response = request.await.unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    let response_body = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(response_body.as_ref(), b"storage_unavailable");
    storage_worker.await.unwrap();

    let metrics_response = app.oneshot(metrics_request()).await.unwrap();
    assert_eq!(metrics_response.status(), StatusCode::OK);
    let metrics_body = metrics_response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes();
    let metrics: serde_json::Value = serde_json::from_slice(&metrics_body).unwrap();

    assert_eq!(metrics["storage_errors_total"], 1);
    assert_eq!(metrics["batches_committed_total"], 0);
    assert_eq!(metrics["events_committed_total"], 0);
}

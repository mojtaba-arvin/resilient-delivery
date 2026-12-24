use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use http_body_util::BodyExt;
use resilient_delivery_collector::{
    append_operation_receipt, open_store, router_with_tenant_credentials_and_limits_and_connection,
    OperationReceipt, ReceiptStatus, ReceiptUpdateOutcome, TenantCredential,
};
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
use tower::ServiceExt;

const TOKEN_A: &str = "tenant-a-receipt-recovery-token-012345";
const TOKEN_B: &str = "tenant-b-receipt-recovery-token-012345";

fn test_directory() -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock must be after Unix epoch")
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "resilient-delivery-receipt-api-{}-{nonce}",
        std::process::id()
    ));
    fs::create_dir_all(&path).unwrap();
    path
}

fn receipt() -> OperationReceipt {
    OperationReceipt {
        schema_version: 1,
        revision: 1,
        operation_id: "receipt-recovery-operation".to_owned(),
        tenant_id: "tenant-a".to_owned(),
        producer_id: "checkout".to_owned(),
        consumer_id: "orders".to_owned(),
        destination_ref: "orders-primary".to_owned(),
        status: ReceiptStatus::Queued,
        created_at: "2026-12-17T00:00:00Z".to_owned(),
        updated_at: "2026-12-17T00:00:00Z".to_owned(),
        expires_at: "2099-12-18T00:00:00Z".to_owned(),
        attempt_count: 0,
        retry_count: 0,
        correlation_id: Some("checkout-request-01".to_owned()),
        traceparent: Some("00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01".to_owned()),
        tracestate: Some("congo=t61rcWkgMzE,vendor=level-two-key".to_owned()),
        failure: None,
    }
}

fn request(path: &str, token: &str) -> Request<Body> {
    Request::builder()
        .method("GET")
        .uri(path)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap()
}

fn credentials() -> [TenantCredential; 2] {
    [
        TenantCredential {
            tenant_id: "tenant-a".to_owned(),
            token: TOKEN_A.to_owned(),
        },
        TenantCredential {
            tenant_id: "tenant-b".to_owned(),
            token: TOKEN_B.to_owned(),
        },
    ]
}

#[tokio::test]
async fn receipt_read_api_recovers_persisted_state_after_database_reopen() {
    let directory = test_directory();
    let database = directory.join("collector.duckdb");
    let expected = receipt();

    {
        let mut connection = open_store(&database).unwrap();
        assert_eq!(
            append_operation_receipt(&mut connection, "tenant-a", &expected).unwrap(),
            ReceiptUpdateOutcome::Inserted
        );
        assert_eq!(
            append_operation_receipt(&mut connection, "tenant-a", &expected).unwrap(),
            ReceiptUpdateOutcome::Duplicate,
            "replaying the committed receipt must be idempotent"
        );
    }

    // Reopen the real DuckDB file before constructing the collector router.
    // The HTTP read path must recover the committed receipt from durable state.
    let connection = Arc::new(Mutex::new(open_store(&database).unwrap()));
    let (app, _queue) = router_with_tenant_credentials_and_limits_and_connection(
        &credentials(),
        4,
        30.0,
        2.0,
        Some(Arc::clone(&connection)),
    );

    let response = app
        .clone()
        .oneshot(request(
            "/v1/operations/receipt-recovery-operation",
            TOKEN_A,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let recovered: OperationReceipt = serde_json::from_slice(&body).unwrap();
    assert_eq!(recovered, expected);

    let response = app
        .clone()
        .oneshot(request(
            "/v1/operations?correlation_id=checkout-request-01",
            TOKEN_A,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let lookup: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(lookup["receipts"].as_array().unwrap().len(), 1);
    assert_eq!(
        lookup["receipts"][0]["operation_id"],
        "receipt-recovery-operation"
    );
    assert_eq!(lookup["receipts"][0]["tenant_id"], "tenant-a");
    assert_eq!(
        lookup["receipts"][0]["correlation_id"],
        "checkout-request-01"
    );

    let response = app
        .clone()
        .oneshot(request(
            "/v1/operations?correlation_id=checkout-request-01",
            TOKEN_B,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let other_tenant_lookup: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(
        other_tenant_lookup["receipts"]
            .as_array()
            .unwrap()
            .is_empty(),
        "correlation lookup must remain tenant-scoped"
    );

    // A different authenticated tenant must not infer the persisted receipt.
    let response = app
        .oneshot(request(
            "/v1/operations/receipt-recovery-operation",
            TOKEN_B,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    drop(connection);
    fs::remove_dir_all(directory).unwrap();
}

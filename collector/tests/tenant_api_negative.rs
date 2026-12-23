use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use resilient_delivery_collector::{router_with_tenant_credentials, TenantCredential};
use tower::ServiceExt;

fn credentials() -> Vec<TenantCredential> {
    vec![TenantCredential {
        tenant_id: "tenant-a".to_owned(),
        token: "tenant-a-test-token-with-sufficient-length".to_owned(),
    }]
}

#[tokio::test]
async fn metrics_and_ingestion_reject_missing_or_unknown_credentials() {
    let (app, _receiver) = router_with_tenant_credentials(&credentials(), 4);

    let missing_metrics_auth = Request::builder()
        .uri("/metrics")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.clone()
            .oneshot(missing_metrics_auth)
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );

    let unknown_metrics_auth = Request::builder()
        .uri("/metrics")
        .header(header::AUTHORIZATION, "Bearer unknown-tenant-token")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.clone()
            .oneshot(unknown_metrics_auth)
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );

    let unknown_ingestion_auth = Request::builder()
        .method("POST")
        .uri("/v1/telemetry/batches")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, "Bearer unknown-tenant-token")
        .body(Body::from(
            r#"{"schemaVersion":1,"events":[{"schemaVersion":1,"routeIndex":0,"outcome":"success","durationMs":1}]}"#,
        ))
        .unwrap();
    assert_eq!(
        app.oneshot(unknown_ingestion_auth).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn caller_cannot_override_authenticated_tenant_identity() {
    let (app, mut receiver) = router_with_tenant_credentials(&credentials(), 4);
    let request = Request::builder()
        .method("POST")
        .uri("/v1/telemetry/batches")
        .header(header::CONTENT_TYPE, "application/json")
        .header(
            header::AUTHORIZATION,
            "Bearer tenant-a-test-token-with-sufficient-length",
        )
        .body(Body::from(
            r#"{"schemaVersion":1,"tenantId":"tenant-b","events":[{"schemaVersion":1,"routeIndex":0,"outcome":"success","durationMs":1}]}"#,
        ))
        .unwrap();

    assert_eq!(
        app.oneshot(request).await.unwrap().status(),
        StatusCode::BAD_REQUEST
    );
    assert!(receiver.try_recv().is_err());
}

#[tokio::test]
async fn operation_lookup_requires_authentication() {
    let (app, _receiver) = router_with_tenant_credentials(&credentials(), 4);
    let request = Request::builder()
        .uri("/v1/operations?correlation_id=correlation-test-1")
        .body(Body::empty())
        .unwrap();

    assert_eq!(
        app.oneshot(request).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn unimplemented_management_and_operation_routes_are_not_exposed() {
    let (app, _receiver) = router_with_tenant_credentials(&credentials(), 4);

    for path in [
        "/v1/admin/tenants",
        "/v1/receipts",
        "/v1/audit",
    ] {
        let request = Request::builder().uri(path).body(Body::empty()).unwrap();
        assert_eq!(
            app.clone().oneshot(request).await.unwrap().status(),
            StatusCode::NOT_FOUND,
            "unexpected route exposure at {path}"
        );
    }
}

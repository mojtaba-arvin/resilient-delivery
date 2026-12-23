use std::sync::Arc;

use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use resilient_delivery_collector::{
    canonical_signing_bytes, router_with_tenant_credentials_and_limits_and_connection_and_signing,
    Observation, Outcome, PersistOutcome, SignatureAlgorithm, SignedEnvelope, SigningKeyConfig,
    StaticKeyring, TelemetryBatch, TenantCredential, VerificationKeyProvider,
};
use ring::signature::{Ed25519KeyPair, KeyPair};
use tower::ServiceExt;

const TOKEN_A: &str = "tenant-a-test-token-0123456789abcdef";
const TOKEN_B: &str = "tenant-b-test-token-0123456789abcdef";

fn payload() -> TelemetryBatch {
    TelemetryBatch {
        schema_version: 1,
        events: vec![Observation {
            schema_version: 1,
            route_index: 2,
            outcome: Outcome::Success,
            duration_ms: 125,
            status: Some(200),
        }],
    }
}

fn key_config(
    key_id: &str,
    tenant_id: &str,
    key_pair: &Ed25519KeyPair,
    revoked: bool,
) -> SigningKeyConfig {
    SigningKeyConfig {
        key_id: key_id.to_owned(),
        tenant_id: tenant_id.to_owned(),
        algorithm: "Ed25519".to_owned(),
        public_key: URL_SAFE_NO_PAD.encode(key_pair.public_key().as_ref()),
        revoked,
    }
}

fn signed_envelope(
    tenant_id: &str,
    key_id: &str,
    key_pair: &Ed25519KeyPair,
    payload: TelemetryBatch,
) -> SignedEnvelope {
    let canonical =
        canonical_signing_bytes(tenant_id, key_id, SignatureAlgorithm::Ed25519, &payload).unwrap();
    SignedEnvelope {
        schema_version: 1,
        key_id: key_id.to_owned(),
        algorithm: "Ed25519".to_owned(),
        payload,
        signature: URL_SAFE_NO_PAD.encode(key_pair.sign(&canonical).as_ref()),
    }
}

fn request(path: &str, token: &str, body: Vec<u8>) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(path)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .unwrap()
}

fn credentials() -> [TenantCredential; 1] {
    [TenantCredential {
        tenant_id: "tenant-a".to_owned(),
        token: TOKEN_A.to_owned(),
    }]
}

#[tokio::test]
async fn signed_batch_is_verified_before_queue_admission() {
    let key_pair = Ed25519KeyPair::from_seed_unchecked(&[21u8; 32]).unwrap();
    let keyring = StaticKeyring::from_configs(vec![key_config(
        "producer-a-2026",
        "tenant-a",
        &key_pair,
        false,
    )])
    .unwrap();
    let provider: Arc<dyn VerificationKeyProvider> = Arc::new(keyring);
    let (app, mut queue) = router_with_tenant_credentials_and_limits_and_connection_and_signing(
        &credentials(),
        8,
        30.0,
        2.0,
        None,
        Some(provider),
        true,
    );
    let batch = payload();
    let envelope = signed_envelope("tenant-a", "producer-a-2026", &key_pair, batch.clone());
    let app_task = tokio::spawn(async move {
        app.oneshot(request(
            "/v1/telemetry/signed-batches",
            TOKEN_A,
            serde_json::to_vec(&envelope).unwrap(),
        ))
        .await
        .unwrap()
    });

    let queued = tokio::time::timeout(std::time::Duration::from_secs(5), queue.recv())
        .await
        .expect("verified batch should be queued before the deadline")
        .expect("verified batch queue must remain open");
    assert_eq!(queued.tenant_id, "tenant-a");
    assert_eq!(queued.batch, batch);
    queued
        .acknowledgement
        .send(Ok(PersistOutcome::Inserted))
        .unwrap();

    let response = tokio::time::timeout(std::time::Duration::from_secs(5), app_task)
        .await
        .expect("ingestion response should complete after persistence acknowledgement")
        .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);
}

#[tokio::test]
async fn signed_idempotency_identity_survives_signing_key_rotation() {
    let old_key = Ed25519KeyPair::from_seed_unchecked(&[33u8; 32]).unwrap();
    let new_key = Ed25519KeyPair::from_seed_unchecked(&[34u8; 32]).unwrap();
    let keyring = StaticKeyring::from_configs(vec![
        key_config("producer-old", "tenant-a", &old_key, false),
        key_config("producer-new", "tenant-a", &new_key, false),
    ])
    .unwrap();
    let provider: Arc<dyn VerificationKeyProvider> = Arc::new(keyring);
    let (app, mut queue) = router_with_tenant_credentials_and_limits_and_connection_and_signing(
        &credentials(),
        8,
        30.0,
        2.0,
        None,
        Some(provider),
        true,
    );
    let batch = payload();
    let old_envelope = signed_envelope("tenant-a", "producer-old", &old_key, batch.clone());
    let new_envelope = signed_envelope("tenant-a", "producer-new", &new_key, batch);

    let first_task = tokio::spawn({
        let app = app.clone();
        async move {
            app.oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/telemetry/signed-batches")
                    .header(header::AUTHORIZATION, format!("Bearer {TOKEN_A}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("idempotency-key", "rotation-replay-01")
                    .body(Body::from(serde_json::to_vec(&old_envelope).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap()
        }
    });
    let first = tokio::time::timeout(std::time::Duration::from_secs(5), queue.recv())
        .await
        .expect("old-key request was not queued")
        .expect("collector queue closed before old-key request");
    let first_idempotency = first
        .idempotency
        .clone()
        .expect("idempotency key must be retained");
    assert_eq!(first_idempotency.0, "tenant-a:rotation-replay-01");
    first
        .acknowledgement
        .send(Ok(PersistOutcome::Inserted))
        .unwrap();
    assert_eq!(
        tokio::time::timeout(std::time::Duration::from_secs(5), first_task)
            .await
            .expect("old-key ingestion did not finish")
            .unwrap()
            .status(),
        StatusCode::ACCEPTED
    );

    let second_task = tokio::spawn({
        let app = app.clone();
        async move {
            app.oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/telemetry/signed-batches")
                    .header(header::AUTHORIZATION, format!("Bearer {TOKEN_A}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("idempotency-key", "rotation-replay-01")
                    .body(Body::from(serde_json::to_vec(&new_envelope).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap()
        }
    });
    let second = tokio::time::timeout(std::time::Duration::from_secs(5), queue.recv())
        .await
        .expect("new-key replay was not queued")
        .expect("collector queue closed before new-key replay");
    let second_idempotency = second
        .idempotency
        .clone()
        .expect("idempotency key must be retained");
    assert_eq!(
        second_idempotency.1, first_idempotency.1,
        "the same payload must retain its idempotency digest across key rotation"
    );
    second
        .acknowledgement
        .send(Ok(PersistOutcome::Duplicate))
        .unwrap();
    assert_eq!(
        tokio::time::timeout(std::time::Duration::from_secs(5), second_task)
            .await
            .expect("new-key replay did not finish")
            .unwrap()
            .status(),
        StatusCode::ACCEPTED
    );
}

#[tokio::test]
async fn tampered_signed_batch_is_rejected_without_queueing() {
    let key_pair = Ed25519KeyPair::from_seed_unchecked(&[22u8; 32]).unwrap();
    let keyring = StaticKeyring::from_configs(vec![key_config(
        "producer-a-2026",
        "tenant-a",
        &key_pair,
        false,
    )])
    .unwrap();
    let provider: Arc<dyn VerificationKeyProvider> = Arc::new(keyring);
    let (app, mut queue) = router_with_tenant_credentials_and_limits_and_connection_and_signing(
        &credentials(),
        8,
        30.0,
        2.0,
        None,
        Some(provider),
        true,
    );
    let mut envelope = signed_envelope("tenant-a", "producer-a-2026", &key_pair, payload());
    envelope.payload.events[0].duration_ms += 1;

    let response = app
        .oneshot(request(
            "/v1/telemetry/signed-batches",
            TOKEN_A,
            serde_json::to_vec(&envelope).unwrap(),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(queue.try_recv().is_err());
}

#[tokio::test]
async fn signed_batch_cannot_be_replayed_across_tenants() {
    let key_pair = Ed25519KeyPair::from_seed_unchecked(&[23u8; 32]).unwrap();
    let keyring = StaticKeyring::from_configs(vec![key_config(
        "producer-a-2026",
        "tenant-a",
        &key_pair,
        false,
    )])
    .unwrap();
    let provider: Arc<dyn VerificationKeyProvider> = Arc::new(keyring);
    let credentials = [
        TenantCredential {
            tenant_id: "tenant-a".to_owned(),
            token: TOKEN_A.to_owned(),
        },
        TenantCredential {
            tenant_id: "tenant-b".to_owned(),
            token: TOKEN_B.to_owned(),
        },
    ];
    let (app, mut queue) = router_with_tenant_credentials_and_limits_and_connection_and_signing(
        &credentials,
        8,
        30.0,
        2.0,
        None,
        Some(provider),
        true,
    );
    let envelope = signed_envelope("tenant-a", "producer-a-2026", &key_pair, payload());

    let response = app
        .oneshot(request(
            "/v1/telemetry/signed-batches",
            TOKEN_B,
            serde_json::to_vec(&envelope).unwrap(),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(queue.try_recv().is_err());
}

#[tokio::test]
async fn unsigned_batch_is_rejected_when_signed_ingress_is_required() {
    let key_pair = Ed25519KeyPair::from_seed_unchecked(&[24u8; 32]).unwrap();
    let keyring = StaticKeyring::from_configs(vec![key_config(
        "producer-a-2026",
        "tenant-a",
        &key_pair,
        false,
    )])
    .unwrap();
    let provider: Arc<dyn VerificationKeyProvider> = Arc::new(keyring);
    let (app, mut queue) = router_with_tenant_credentials_and_limits_and_connection_and_signing(
        &credentials(),
        8,
        30.0,
        2.0,
        None,
        Some(provider),
        true,
    );

    let response = app
        .oneshot(request(
            "/v1/telemetry/batches",
            TOKEN_A,
            serde_json::to_vec(&payload()).unwrap(),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(queue.try_recv().is_err());
}

#[tokio::test]
async fn signed_ingress_fails_closed_without_a_configured_key_provider() {
    let (app, mut queue) = router_with_tenant_credentials_and_limits_and_connection_and_signing(
        &credentials(),
        8,
        30.0,
        2.0,
        None,
        None,
        false,
    );
    let response = app
        .oneshot(request(
            "/v1/telemetry/signed-batches",
            TOKEN_A,
            serde_json::to_vec(&payload()).unwrap(),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert!(queue.try_recv().is_err());
}

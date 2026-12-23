use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use resilient_delivery_collector::{
    router_with_tenant_credentials_and_limits, PersistOutcome, TenantCredential,
};
use std::time::Duration;
use tower::ServiceExt;

const TOKENS: [&str; 4] = [
    "tenant-a-queue-saturation-token-0001",
    "tenant-b-queue-saturation-token-0002",
    "tenant-c-queue-saturation-token-0003",
    "tenant-d-queue-saturation-token-0004",
];

fn credentials() -> [TenantCredential; 4] {
    std::array::from_fn(|index| TenantCredential {
        tenant_id: format!("tenant-{}", (b'a' + index as u8) as char),
        token: TOKENS[index].to_owned(),
    })
}

fn batch_request(token: &str) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri("/v1/telemetry/batches")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            r#"{"schemaVersion":1,"events":[{"schemaVersion":1,"routeIndex":0,"outcome":"success","durationMs":10}]}"#,
        ))
        .unwrap()
}

async fn wait_for_queue_len(
    queue: &tokio::sync::mpsc::Receiver<resilient_delivery_collector::QueuedBatch>,
    expected: usize,
) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while queue.len() != expected {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("collector queue did not reach the expected saturation level");
}

#[tokio::test]
async fn global_queue_saturation_rejects_without_losing_in_flight_work() {
    // Four tenants share a two-slot channel. Per-tenant pending limits still
    // allow tenant D to attempt admission after A is held by the worker and
    // B/C fill the channel, so this exercises the global try_send saturation
    // path rather than a tenant-local pending quota.
    let (app, mut queue) =
        router_with_tenant_credentials_and_limits(&credentials(), 2, 30.0, 2.0);

    let first = tokio::spawn({
        let app = app.clone();
        async move { app.oneshot(batch_request(TOKENS[0])).await.unwrap() }
    });
    let in_flight = tokio::time::timeout(Duration::from_secs(5), queue.recv())
        .await
        .expect("first tenant request was not admitted")
        .expect("collector queue closed before first request");

    let second = tokio::spawn({
        let app = app.clone();
        async move { app.oneshot(batch_request(TOKENS[1])).await.unwrap() }
    });
    let third = tokio::spawn({
        let app = app.clone();
        async move { app.oneshot(batch_request(TOKENS[2])).await.unwrap() }
    });
    wait_for_queue_len(&queue, 2).await;

    let rejected = app
        .clone()
        .oneshot(batch_request(TOKENS[3]))
        .await
        .unwrap();
    assert_eq!(rejected.status(), StatusCode::SERVICE_UNAVAILABLE);

    in_flight
        .acknowledgement
        .send(Ok(PersistOutcome::Inserted))
        .expect("first request handler dropped its acknowledgement");
    for _ in 0..2 {
        let queued = queue.recv().await.expect("queued request disappeared");
        queued
            .acknowledgement
            .send(Ok(PersistOutcome::Inserted))
            .expect("queued request handler dropped its acknowledgement");
    }

    assert_eq!(first.await.unwrap().status(), StatusCode::ACCEPTED);
    assert_eq!(second.await.unwrap().status(), StatusCode::ACCEPTED);
    assert_eq!(third.await.unwrap().status(), StatusCode::ACCEPTED);
}

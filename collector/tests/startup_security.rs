use resilient_delivery_collector::{
    append_operation_receipt, open_store, OperationReceipt, ReceiptStatus, ReceiptUpdateOutcome,
};
use std::{
    fs,
    io::{self, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const OLD_CREDENTIAL: &str = "old-credential-token-with-at-least-32-bytes";
const NEW_CREDENTIAL: &str = "new-credential-token-with-at-least-32-bytes";
const OPERATION_ID: &str = "credential-rotation-operation";

struct CollectorProcess(Child);

impl CollectorProcess {
    fn stop(mut self) {
        self.0.kill().expect("stop collector process");
        self.0.wait().expect("reap collector process");
    }
}

impl Drop for CollectorProcess {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn request_operation_response(address: SocketAddr, token: &str) -> io::Result<(u16, String)> {
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(1))?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    write!(
        stream,
        "GET /v1/operations/{OPERATION_ID} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
    )?;

    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    let (headers, body) = response
        .split_once("\r\n\r\n")
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing HTTP response body"))?;
    let status = headers
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing HTTP status line"))?
        .parse::<u16>()
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    Ok((status, body.to_owned()))
}

fn wait_for_operation_response(address: SocketAddr, token: &str) -> (u16, String) {
    for _ in 0..200 {
        if let Ok(response) = request_operation_response(address, token) {
            return response;
        }
        thread::sleep(Duration::from_millis(25));
    }
    panic!("collector did not become ready on {address}");
}

fn assert_operation_receipt_response(address: SocketAddr, token: &str) {
    let (status, body) = wait_for_operation_response(address, token);
    assert_eq!(
        status, 200,
        "credential must read the tenant's persisted receipt"
    );
    let receipt: serde_json::Value =
        serde_json::from_str(&body).expect("parse persisted operation receipt");
    assert_eq!(receipt["operation_id"], OPERATION_ID);
    assert_eq!(receipt["tenant_id"], "tenant-a");
}

fn start_collector(
    address: SocketAddr,
    database: &std::path::Path,
    credentials: &str,
) -> CollectorProcess {
    let child = Command::new(env!("CARGO_BIN_EXE_resilient-delivery-collector"))
        .env("COLLECTOR_TENANT_CREDENTIALS", credentials)
        .env_remove("COLLECTOR_BEARER_TOKEN")
        .env_remove("COLLECTOR_TENANT_TOKENS")
        .env("COLLECTOR_BIND", address.to_string())
        .env("COLLECTOR_DATABASE_PATH", database)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("launch collector binary");
    CollectorProcess(child)
}

#[test]
fn shared_storage_collector_rejects_multiple_tenant_ids_before_startup() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before Unix epoch")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "resilient-delivery-multi-token-startup-{}-{nonce}",
        std::process::id()
    ));
    fs::create_dir_all(&directory).expect("create isolated test directory");
    let database = directory.join("collector.duckdb");
    let reservation = TcpListener::bind("127.0.0.1:0").expect("reserve ephemeral port");
    let address = reservation.local_addr().expect("read reserved port");
    drop(reservation);

    let mut child = Command::new(env!("CARGO_BIN_EXE_resilient-delivery-collector"))
        .env(
            "COLLECTOR_TENANT_TOKENS",
            r#"["tenant-a-token-with-at-least-32-characters","tenant-b-token-with-at-least-32-characters"]"#,
        )
        .env_remove("COLLECTOR_BEARER_TOKEN")
        .env("COLLECTOR_BIND", address.to_string())
        .env("COLLECTOR_DATABASE_PATH", &database)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("launch collector binary");

    let mut exit_status = None;
    for _ in 0..200 {
        if let Some(status) = child.try_wait().expect("poll collector startup") {
            exit_status = Some(status);
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    let Some(status) = exit_status else {
        let _ = child.kill();
        let _ = child.wait();
        let _ = fs::remove_dir_all(&directory);
        panic!("collector did not fail closed on multiple shared-storage tenant IDs");
    };

    assert!(
        !status.success(),
        "collector unexpectedly accepted multiple tenant IDs"
    );
    assert!(
        !database.exists(),
        "collector opened shared storage before rejecting multiple tokens"
    );
    assert!(
        TcpListener::bind(address).is_ok(),
        "collector bound its listener before rejecting multiple tokens"
    );
    fs::remove_dir_all(directory).expect("remove isolated test directory");
}

#[test]
fn shared_storage_collector_accepts_same_tenant_rotation_overlap_and_revokes_retired_token() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before Unix epoch")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "resilient-delivery-credential-rotation-{}-{nonce}",
        std::process::id()
    ));
    fs::create_dir_all(&directory).expect("create isolated test directory");
    let database = directory.join("collector.duckdb");
    let mut connection = open_store(&database).expect("initialize tenant-scoped receipt storage");
    let receipt = OperationReceipt {
        schema_version: 1,
        revision: 1,
        operation_id: OPERATION_ID.to_owned(),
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
        correlation_id: Some("checkout-request-rotation".to_owned()),
        traceparent: None,
        tracestate: None,
        failure: None,
    };
    assert_eq!(
        append_operation_receipt(&mut connection, "tenant-a", &receipt)
            .expect("persist tenant-scoped receipt"),
        ReceiptUpdateOutcome::Inserted
    );
    drop(connection);

    let reservation = TcpListener::bind("127.0.0.1:0").expect("reserve ephemeral port");
    let address = reservation.local_addr().expect("read reserved port");
    drop(reservation);

    let overlap_credentials = format!(
        r#"[{{"tenant_id":"tenant-a","token":"{OLD_CREDENTIAL}"}},{{"tenant_id":"tenant-a","token":"{NEW_CREDENTIAL}"}}]"#
    );
    let overlap_process = start_collector(address, &database, &overlap_credentials);
    assert_operation_receipt_response(address, OLD_CREDENTIAL);
    assert_operation_receipt_response(address, NEW_CREDENTIAL);
    overlap_process.stop();

    let replacement_reservation =
        TcpListener::bind("127.0.0.1:0").expect("reserve replacement collector port");
    let replacement_address = replacement_reservation
        .local_addr()
        .expect("read replacement collector port");
    drop(replacement_reservation);

    let replacement_credentials =
        format!(r#"[{{"tenant_id":"tenant-a","token":"{NEW_CREDENTIAL}"}}]"#);
    let replacement_process =
        start_collector(replacement_address, &database, &replacement_credentials);
    assert_operation_receipt_response(replacement_address, NEW_CREDENTIAL);
    assert_eq!(
        request_operation_response(replacement_address, OLD_CREDENTIAL)
            .expect("request with retired credential")
            .0,
        401,
        "retired credential must be rejected after collector restart"
    );
    assert_operation_receipt_response(replacement_address, NEW_CREDENTIAL);
    replacement_process.stop();

    fs::remove_dir_all(directory).expect("remove isolated test directory");
}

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

fn request_metrics_status(address: SocketAddr, token: &str) -> io::Result<u16> {
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(1))?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    write!(
        stream,
        "GET /metrics HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
    )?;

    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    response
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing HTTP status line"))?
        .parse::<u16>()
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

fn wait_for_metrics_status(address: SocketAddr, token: &str) -> u16 {
    for _ in 0..200 {
        if let Ok(status) = request_metrics_status(address, token) {
            return status;
        }
        thread::sleep(Duration::from_millis(25));
    }
    panic!("collector did not become ready on {address}");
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
    let reservation = TcpListener::bind("127.0.0.1:0").expect("reserve ephemeral port");
    let address = reservation.local_addr().expect("read reserved port");
    drop(reservation);

    let overlap_credentials = format!(
        r#"[{{"tenant_id":"tenant-a","token":"{OLD_CREDENTIAL}"}},{{"tenant_id":"tenant-a","token":"{NEW_CREDENTIAL}"}}]"#
    );
    let overlap_process = start_collector(address, &database, &overlap_credentials);
    assert_eq!(
        wait_for_metrics_status(address, OLD_CREDENTIAL),
        200,
        "old credential must remain valid during the configured overlap"
    );
    assert_eq!(
        request_metrics_status(address, NEW_CREDENTIAL)
            .expect("request with replacement credential"),
        200,
        "replacement credential must be valid during the configured overlap"
    );
    overlap_process.stop();

    assert!(
        database.exists(),
        "collector did not initialize tenant storage before credential rotation"
    );
    let replacement_reservation = TcpListener::bind("127.0.0.1:0")
        .expect("reserve replacement collector port");
    let replacement_address = replacement_reservation
        .local_addr()
        .expect("read replacement collector port");
    drop(replacement_reservation);

    let replacement_credentials =
        format!(r#"[{{"tenant_id":"tenant-a","token":"{NEW_CREDENTIAL}"}}]"#);
    let replacement_process =
        start_collector(replacement_address, &database, &replacement_credentials);
    assert_eq!(
        wait_for_metrics_status(replacement_address, NEW_CREDENTIAL),
        200,
        "replacement credential must remain valid after the old credential is removed"
    );
    assert_eq!(
        request_metrics_status(replacement_address, OLD_CREDENTIAL)
            .expect("request with retired credential"),
        401,
        "retired credential must be rejected after collector restart"
    );
    assert_eq!(
        request_metrics_status(replacement_address, NEW_CREDENTIAL)
            .expect("recheck replacement credential"),
        200,
        "rejecting the retired credential must not invalidate the replacement"
    );
    replacement_process.stop();

    fs::remove_dir_all(directory).expect("remove isolated test directory");
}

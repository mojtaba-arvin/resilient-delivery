use duckdb::{params, Connection};
use resilient_delivery_collector::{
    open_store, persist_batch_idempotent_for_tenant, Observation, Outcome, PersistOutcome,
    TelemetryBatch,
};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

fn test_directory() -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before Unix epoch")
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "resilient-delivery-duckdb-backup-{}-{nonce}",
        std::process::id()
    ));
    fs::create_dir_all(&path).expect("create test directory");
    path
}

fn tenant_batch(route_index: u8) -> TelemetryBatch {
    TelemetryBatch {
        schema_version: 1,
        events: vec![Observation {
            schema_version: 1,
            route_index,
            outcome: Outcome::Success,
            duration_ms: 17,
            status: Some(200),
        }],
    }
}

fn assert_tenant_rows(connection: &Connection, tenant_id: &str, expected: i64) {
    let count: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM observations WHERE tenant_id = ?",
            params![tenant_id],
            |row| row.get(0),
        )
        .expect("query tenant observation count");
    assert_eq!(count, expected, "observation count for {tenant_id}");

    let receipts: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM batch_receipts WHERE tenant_id = ?",
            params![tenant_id],
            |row| row.get(0),
        )
        .expect("query tenant receipt count");
    assert_eq!(receipts, expected, "receipt count for {tenant_id}");
}

#[test]
fn backup_and_restore_preserve_a_real_duckdb_database() {
    let directory = test_directory();
    let database = directory.join("collector.duckdb");
    let backup = directory.join("backups/collector.duckdb");
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../scripts/backup-restore.mjs");

    let mut connection = open_store(&database).expect("initialize tenant-aware DuckDB");
    assert_eq!(
        persist_batch_idempotent_for_tenant(
            &mut connection,
            "tenant-a",
            &tenant_batch(0),
            Some(("shared-key", "digest-a")),
        )
        .expect("persist tenant A batch"),
        PersistOutcome::Inserted
    );
    assert_eq!(
        persist_batch_idempotent_for_tenant(
            &mut connection,
            "tenant-b",
            &tenant_batch(1),
            Some(("shared-key", "digest-b")),
        )
        .expect("persist tenant B batch with the same key"),
        PersistOutcome::Inserted
    );
    connection
        .execute_batch("CHECKPOINT")
        .expect("checkpoint source database");
    drop(connection);

    let result = Command::new("node")
        .arg(&script)
        .arg("backup")
        .arg(&database)
        .arg(&backup)
        .output()
        .expect("run backup script");
    assert!(
        result.status.success(),
        "backup script failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );

    let connection = Connection::open(&database).expect("reopen source DuckDB");
    connection
        .execute_batch("DELETE FROM observations; DELETE FROM batch_receipts; CHECKPOINT")
        .expect("mutate source after backup");
    drop(connection);

    let result = Command::new("node")
        .arg(&script)
        .arg("restore")
        .arg(&backup)
        .arg(&database)
        .output()
        .expect("run restore script");
    assert!(
        result.status.success(),
        "restore script failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );

    let connection = open_store(&database).expect("open restored tenant-aware DuckDB");
    assert_tenant_rows(&connection, "tenant-a", 1);
    assert_tenant_rows(&connection, "tenant-b", 1);

    let digest_a: String = connection
        .query_row(
            "SELECT payload_sha256 FROM batch_receipts WHERE tenant_id = 'tenant-a' AND idempotency_key = 'shared-key'",
            [],
            |row| row.get(0),
        )
        .expect("read tenant A receipt");
    let digest_b: String = connection
        .query_row(
            "SELECT payload_sha256 FROM batch_receipts WHERE tenant_id = 'tenant-b' AND idempotency_key = 'shared-key'",
            [],
            |row| row.get(0),
        )
        .expect("read tenant B receipt");
    assert_eq!(digest_a, "digest-a");
    assert_eq!(digest_b, "digest-b");

    drop(connection);
    fs::remove_dir_all(directory).expect("remove test directory");
}

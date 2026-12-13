use duckdb::Connection;
use resilient_delivery_collector::{
    export_parquet, open_store, persist_batch, Observation, Outcome, TelemetryBatch,
};
#[cfg(unix)]
use std::os::unix::{fs::PermissionsExt, process::CommandExt};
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
        "resilient-delivery-parquet-restore-{}-{nonce}",
        std::process::id()
    ));
    fs::create_dir_all(&path).expect("create test directory");
    path
}

fn parquet_row_count(path: &std::path::Path) -> i64 {
    let escaped = path.to_string_lossy().replace('\'', "''");
    let connection = Connection::open_in_memory().expect("open query connection");
    connection
        .query_row(
            &format!("SELECT COUNT(*) FROM read_parquet('{escaped}')"),
            [],
            |row| row.get(0),
        )
        .expect("query Parquet row count")
}

#[cfg(unix)]
#[test]
fn export_parquet_cli_preserves_snapshot_when_destination_directory_is_unwritable() {
    let directory = test_directory();
    let database_directory = directory.join("database");
    let parquet_directory = directory.join("parquet");
    fs::create_dir_all(&database_directory).expect("create database directory");
    fs::create_dir_all(&parquet_directory).expect("create Parquet directory");
    // The workstation image runs as root with umask 077. Make only the
    // database path traversable/writable by the unprivileged test child.
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o755))
        .expect("allow the test child to traverse its parent directory");
    fs::set_permissions(&database_directory, fs::Permissions::from_mode(0o777))
        .expect("allow the test child to open the database read-write");
    fs::set_permissions(&parquet_directory, fs::Permissions::from_mode(0o755))
        .expect("allow the test child to read the previous snapshot");
    let database = database_directory.join("collector.duckdb");
    let parquet = parquet_directory.join("telemetry.parquet");
    let export_binary = directory.join("export_parquet");
    fs::copy(env!("CARGO_BIN_EXE_export_parquet"), &export_binary)
        .expect("copy export utility for the unprivileged child");
    fs::set_permissions(&export_binary, fs::Permissions::from_mode(0o755))
        .expect("make copied export utility executable by the test child");

    let mut connection = open_store(&database).expect("create collector database");
    let batch = TelemetryBatch {
        schema_version: 1,
        events: vec![Observation {
            schema_version: 1,
            route_index: 3,
            outcome: Outcome::Success,
            duration_ms: 99,
            status: Some(204),
        }],
    };
    persist_batch(&mut connection, &batch).expect("persist observation");
    export_parquet(&connection, &parquet).expect("write previous valid snapshot");
    drop(connection);
    fs::set_permissions(&database, fs::Permissions::from_mode(0o666))
        .expect("allow the test child to open the database read-write");
    fs::set_permissions(&parquet, fs::Permissions::from_mode(0o644))
        .expect("allow the test child to read the previous snapshot");
    let previous_snapshot = fs::read(&parquet).expect("read previous snapshot");

    fs::set_permissions(&parquet_directory, fs::Permissions::from_mode(0o555))
        .expect("make Parquet directory readable but not writable");
    let mut command = Command::new(&export_binary);
    command.arg(&database).arg(&parquet).env("HOME", "/tmp");
    // Root bypasses ordinary directory write bits. Drop only the child
    // process to an unprivileged UID so the same failure is tested in the
    // root-based workstation image and in ordinary developer/CI runs.
    #[cfg(unix)]
    if unsafe { libc::geteuid() } == 0 {
        command.uid(65534).gid(65534);
    }
    let result = command.output().expect("run export-parquet utility");
    fs::set_permissions(&parquet_directory, fs::Permissions::from_mode(0o700))
        .expect("restore Parquet directory permissions");

    assert!(!result.status.success(), "unwritable destination must fail");
    assert_eq!(
        fs::read(&parquet).expect("read preserved snapshot"),
        previous_snapshot,
        "failed export must not replace the previous Parquet snapshot"
    );
    fs::remove_dir_all(directory).expect("remove test directory");
}

#[test]
fn export_parquet_cli_rebuilds_stale_snapshot_from_restored_duckdb() {
    let directory = test_directory();
    let database = directory.join("collector.duckdb");
    let stale_database = directory.join("stale.duckdb");
    let parquet = directory.join("telemetry.parquet");

    let mut connection = open_store(&database).expect("create collector database");
    let batch = TelemetryBatch {
        schema_version: 1,
        events: vec![Observation {
            schema_version: 1,
            route_index: 7,
            outcome: Outcome::Success,
            duration_ms: 321,
            status: Some(201),
        }],
    };
    persist_batch(&mut connection, &batch).expect("persist restored observation");
    drop(connection);

    // Seed a valid but stale snapshot with deliberately different values.
    let stale = Connection::open(&stale_database).expect("create stale snapshot source");
    stale
        .execute_batch(
            "CREATE TABLE stale (
                schema_version UTINYINT,
                route_index UTINYINT,
                outcome VARCHAR,
                duration_ms UINTEGER,
                status USMALLINT,
                ingested_at TIMESTAMP
            );
            INSERT INTO stale VALUES (1, 1, 'network_error', 1, 503, CURRENT_TIMESTAMP);",
        )
        .expect("create stale Parquet row");
    let escaped = parquet.to_string_lossy().replace('\'', "''");
    stale
        .execute_batch(&format!(
            "COPY stale TO '{escaped}' (FORMAT PARQUET, COMPRESSION ZSTD)"
        ))
        .expect("write stale Parquet snapshot");
    drop(stale);
    assert_eq!(parquet_row_count(&parquet), 1);

    let result = Command::new(env!("CARGO_BIN_EXE_export_parquet"))
        .arg(&database)
        .arg(&parquet)
        .output()
        .expect("run export-parquet utility");
    assert!(
        result.status.success(),
        "export utility failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );

    let connection = Connection::open_in_memory().expect("open verification connection");
    let escaped = parquet.to_string_lossy().replace('\'', "''");
    let (count, route_index, outcome, duration_ms, status): (i64, u8, String, u32, u16) =
        connection
            .query_row(
                &format!(
                    "SELECT COUNT(*), MIN(route_index), MIN(outcome), MIN(duration_ms), MIN(status) FROM read_parquet('{escaped}')"
                ),
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
            )
            .expect("read regenerated Parquet snapshot");
    assert_eq!(count, 1);
    assert_eq!(route_index, 7);
    assert_eq!(outcome, "success");
    assert_eq!(duration_ms, 321);
    assert_eq!(status, 201);

    // An unsupported database must fail before replacing the last good snapshot.
    let previous_snapshot = fs::read(&parquet).expect("read last good Parquet snapshot");
    let unsupported = directory.join("unsupported.duckdb");
    let unsupported_connection =
        Connection::open(&unsupported).expect("create unsupported database");
    unsupported_connection
        .execute_batch(
            "CREATE TABLE collector_schema_migrations (
                version INTEGER PRIMARY KEY,
                applied_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
            );
            INSERT INTO collector_schema_migrations (version) VALUES (2);",
        )
        .expect("mark unsupported schema version");
    drop(unsupported_connection);

    let result = Command::new(env!("CARGO_BIN_EXE_export_parquet"))
        .arg(&unsupported)
        .arg(&parquet)
        .output()
        .expect("run export utility against unsupported database");
    assert!(
        !result.status.success(),
        "unsupported schema must fail closed"
    );
    assert_eq!(
        fs::read(&parquet).expect("read preserved Parquet snapshot"),
        previous_snapshot,
        "failed export must leave the previous Parquet bytes intact"
    );
    assert_eq!(
        parquet_row_count(&parquet),
        1,
        "failed export must preserve snapshot"
    );

    fs::remove_dir_all(directory).expect("remove test directory");
}

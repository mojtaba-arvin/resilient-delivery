use resilient_delivery_collector::storage::{export_parquet, open_store};
use std::{
    env, fs,
    fs::File,
    path::{Path, PathBuf},
    process,
};

fn sibling_candidate(destination: &Path) -> PathBuf {
    let mut name = destination.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".rebuild-{}.tmp", process::id()));
    destination.with_file_name(name)
}

fn cleanup_candidate(candidate: &Path) {
    let _ = fs::remove_file(candidate);
    let mut temporary_name = candidate.file_name().unwrap_or_default().to_os_string();
    temporary_name.push(".tmp");
    let _ = fs::remove_file(candidate.with_file_name(temporary_name));
}

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut args = env::args_os().skip(1);
    let database = args
        .next()
        .map(PathBuf::from)
        .or_else(|| env::var_os("COLLECTOR_DATABASE_PATH").map(PathBuf::from))
        .ok_or("usage: export-parquet <collector.duckdb> <telemetry.parquet>")?;
    let parquet = args
        .next()
        .map(PathBuf::from)
        .or_else(|| env::var_os("COLLECTOR_PARQUET_PATH").map(PathBuf::from))
        .ok_or("usage: export-parquet <collector.duckdb> <telemetry.parquet>")?;
    if args.next().is_some() {
        return Err("usage: export-parquet <collector.duckdb> <telemetry.parquet>".into());
    }
    if !database.is_file() {
        return Err(format!("DuckDB database does not exist: {}", database.display()).into());
    }
    if database == parquet {
        return Err("DuckDB database and Parquet destination must be different files".into());
    }

    // Opening through the normal store path validates the supported schema
    // version before rebuilding the derived Parquet snapshot.
    let connection = open_store(&database)?;
    let expected_rows: i64 =
        connection.query_row("SELECT COUNT(*) FROM observations", [], |row| row.get(0))?;
    let candidate = sibling_candidate(&parquet);
    cleanup_candidate(&candidate);

    let result = (|| {
        export_parquet(&connection, &candidate)?;
        let escaped = candidate.to_string_lossy().replace('\'', "''");
        let actual_rows: i64 = connection.query_row(
            &format!("SELECT COUNT(*) FROM read_parquet('{escaped}')"),
            [],
            |row| row.get(0),
        )?;
        if actual_rows != expected_rows {
            return Err(format!(
                "Parquet row count mismatch: DuckDB has {expected_rows}, snapshot has {actual_rows}"
            )
            .into());
        }

        fs::rename(&candidate, &parquet)?;
        if let Some(parent) = parquet
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            File::open(parent)?.sync_all()?;
        }
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    })();

    if result.is_err() {
        cleanup_candidate(&candidate);
    }
    result?;
    eprintln!(
        "regenerated Parquet snapshot {} from {} (rows={expected_rows})",
        parquet.display(),
        database.display()
    );
    Ok(())
}

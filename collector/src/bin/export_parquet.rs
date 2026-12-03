use resilient_delivery_collector::storage::{export_parquet, open_store};
use std::{env, path::PathBuf};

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

    // Opening through the normal store path validates the supported schema
    // version before rebuilding the derived Parquet snapshot.
    let connection = open_store(&database)?;
    export_parquet(&connection, &parquet)?;
    eprintln!(
        "regenerated Parquet snapshot {} from {}",
        parquet.display(),
        database.display()
    );
    Ok(())
}

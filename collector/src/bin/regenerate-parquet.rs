use resilient_delivery_collector::regenerate_parquet;
use std::{env, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut args = env::args_os().skip(1);
    let database = args
        .next()
        .map(PathBuf::from)
        .or_else(|| env::var_os("COLLECTOR_DATABASE_PATH").map(PathBuf::from))
        .ok_or("usage: regenerate-parquet <collector.duckdb> <telemetry.parquet>")?;
    let parquet = args
        .next()
        .map(PathBuf::from)
        .or_else(|| env::var_os("COLLECTOR_PARQUET_PATH").map(PathBuf::from))
        .ok_or("usage: regenerate-parquet <collector.duckdb> <telemetry.parquet>")?;
    if args.next().is_some() {
        return Err("usage: regenerate-parquet <collector.duckdb> <telemetry.parquet>".into());
    }

    let rows = regenerate_parquet(&database, &parquet)?;
    eprintln!(
        "regenerated Parquet snapshot from {} DuckDB observations at {}",
        rows,
        parquet.display()
    );
    Ok(())
}

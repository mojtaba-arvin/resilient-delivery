# syntax=docker/dockerfile:1
FROM rust:1.89-bookworm AS builder
RUN apt-get update \
    && apt-get install -y --no-install-recommends cmake clang pkg-config \
    && rm -rf /var/lib/apt/lists/*
ENV CXXFLAGS="-include cstdint" CARGO_TARGET_DIR=/app/target CARGO_BUILD_JOBS=2 CMAKE_BUILD_PARALLEL_LEVEL=2
WORKDIR /app
COPY collector/Cargo.toml ./collector/Cargo.toml
COPY collector/Cargo.lock ./collector/Cargo.lock
COPY collector/src ./collector/src
RUN cargo build --locked --release --bins --manifest-path collector/Cargo.toml

FROM debian:bookworm-slim AS runtime-base
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates libstdc++6 curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --create-home collector \
    && mkdir -p /data \
    && chown collector:collector /data
USER 10001:10001
ENV COLLECTOR_BIND=0.0.0.0:8080 \
    COLLECTOR_DATABASE_PATH=/data/collector.duckdb \
    COLLECTOR_PARQUET_PATH=/data/telemetry.parquet
VOLUME ["/data"]
EXPOSE 8080
HEALTHCHECK --interval=20s --timeout=3s --start-period=30s --retries=3 \
    CMD curl --fail --silent http://127.0.0.1:8080/healthz >/dev/null || exit 1
ENTRYPOINT ["/usr/local/bin/collector"]

# CI packages the exact release binaries built and tested by the rust-collector job.
# The default runtime target below remains a self-contained source build.
FROM runtime-base AS runtime-prebuilt
COPY --chmod=0755 .ci/collector-release/resilient-delivery-collector /usr/local/bin/collector
COPY --chmod=0755 .ci/collector-release/compact /usr/local/bin/compact
COPY --chmod=0755 .ci/collector-release/export_parquet /usr/local/bin/export-parquet

FROM runtime-base AS runtime
COPY --from=builder /app/target/release/resilient-delivery-collector /usr/local/bin/collector
COPY --from=builder /app/target/release/compact /usr/local/bin/compact
COPY --from=builder /app/target/release/export_parquet /usr/local/bin/export-parquet

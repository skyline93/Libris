# syntax=docker/dockerfile:1

# Build the web client (including the Service Worker).
FROM node:22-bookworm-slim AS web
RUN corepack enable
WORKDIR /app
COPY package.json pnpm-lock.yaml ./
COPY web/package.json web/pnpm-lock.yaml web/
RUN pnpm --dir web install --frozen-lockfile
COPY vendor/foliate-js vendor/foliate-js
COPY web web
RUN pnpm --dir web build

# Build the Rust server.
FROM rust:1-bookworm AS server
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY server server
RUN cargo build --release --bin libris-server

# Runtime image.
FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl sqlite3 \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --home-dir /data --shell /usr/sbin/nologin libris \
    && mkdir -p /data \
    && chown libris:libris /data

COPY --from=server /app/target/release/libris-server /usr/local/bin/libris-server
COPY --from=web /app/web/dist /app/web/dist

ENV LIBRIS_DATA_DIR=/data \
    LIBRIS_WEB_DIR=/app/web/dist \
    LIBRIS_BIND=0.0.0.0:8080 \
    RUST_LOG=info

VOLUME ["/data"]
EXPOSE 8080
USER libris

HEALTHCHECK --interval=30s --timeout=3s --start-period=10s \
    CMD curl -fsS http://127.0.0.1:8080/api/health || exit 1

ENTRYPOINT ["libris-server"]

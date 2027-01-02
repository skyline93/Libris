#!/usr/bin/env bash
# Build the web client and a static Linux x86_64 binary for the VPS.
#
# The development machine is an Apple Silicon Mac; the VPS is x86_64 Ubuntu
# with no Rust, Node or Docker installed. Docker Desktop emulates amd64, so the
# binary is cross-built in a musl image and copied out as a single static file.
set -euo pipefail

root=$(git rev-parse --show-toplevel)
out=${1:-/tmp/libris-server-linux}
image=${BUILD_IMAGE:-rust:1-alpine}
target_volume=${TARGET_VOLUME:-libris-target-amd64}
registry_volume=${REGISTRY_VOLUME:-libris-registry}

cd "$root"

echo "==> web client"
pnpm --dir web build

echo "==> linux binary (x86_64, musl static)"
docker run --rm --platform linux/amd64 \
  -v "$root":/src \
  -v "$registry_volume":/root/.cargo/registry \
  -v "$target_volume":/src/target \
  -w /src "$image" \
  sh -c 'apk add --no-cache musl-dev gcc make >/dev/null && cargo build --release -p libris-server'

docker run --rm --platform linux/amd64 -v "$target_volume":/target alpine:3 \
  sh -c 'cat /target/release/libris-server' >"$out"
chmod +x "$out"
if ! file -b "$out" | grep -q 'ELF 64-bit.*x86-64'; then
  echo "unexpected binary format: $(file -b "$out")" >&2
  exit 1
fi

echo "==> smoke test in a container"
docker run --rm --platform linux/amd64 \
  -v "$out":/srv/libris-server:ro \
  -v "$root/web/dist":/web:ro \
  -e LIBRIS_DATA_DIR=/tmp/data -e LIBRIS_WEB_DIR=/web -e LIBRIS_BIND=127.0.0.1:8080 \
  alpine:3 sh -c '
    mkdir -p /tmp/data
    /srv/libris-server >/tmp/log 2>&1 &
    for _ in $(seq 1 20); do
      if wget -qO- http://127.0.0.1:8080/api/health 2>/dev/null; then echo; exit 0; fi
      sleep 0.5
    done
    cat /tmp/log
    exit 1
  '

echo "built $out"

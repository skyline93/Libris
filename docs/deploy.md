# Deployment

Libris is a single Rust binary that serves both the JSON API under `/api` and
the built web client. It keeps its data in one directory (`LIBRIS_DATA_DIR`).

## Quick start with Docker

The repository ships a multi-stage `Dockerfile` and a Compose setup that runs
Libris behind [Caddy](https://caddyserver.com/) for automatic HTTPS.

1. Clone the repository with its submodule:
   `git clone --recurse-submodules https://github.com/skyline93/Libris.git`
2. Point a domain at the machine, or use `localhost` for a local test.
3. Create the stack from the repository root:

```sh
LIBRIS_DOMAIN=books.example.com docker compose up -d --build
```

4. Open `https://books.example.com` (or `https://localhost`). Import an EPUB
   from the library toolbar and it appears on the shelf.

The first build compiles the web client and the Rust server, so it takes a few
minutes. Later builds reuse the Docker layer cache.

> **Authentication:** Libris does not yet ship built-in authentication. Do not
> expose it directly to the public internet. Put it behind Caddy
> `basic_auth`, a private network such as Tailscale, or a VPN.

### Services and volumes

| Service | Purpose | Volumes |
| --- | --- | --- |
| `libris` | API and web client on port 8080 (not published to the host) | `libris-data` at `/data` |
| `caddy` | TLS termination, HTTP/2 and reverse proxy on ports 80/443 | `./deploy/Caddyfile`, `caddy-data`, `caddy-config` |

Caddy obtains and renews certificates automatically. For a LAN-only install
where you do not want public certificates, remove the `caddy` service and
publish Libris on a private address instead:

```sh
docker run -d --name libris --restart unless-stopped \
  -p 127.0.0.1:8080:8080 \
  -v libris-data:/data \
  libris:latest
```

### Adding basic auth to Caddy

Generate a password hash with `docker run --rm caddy:2-alpine caddy hash-password`
and add a `basic_auth` block inside the site in `deploy/Caddyfile`:

```caddyfile
{$LIBRIS_DOMAIN:localhost} {
	encode zstd gzip
	basic_auth {
		admin $2a$14$replace-with-your-hash
	}
	reverse_proxy libris:8080
}
```

## Running without Docker

Requirements: a recent Rust toolchain and Node.js 22 with pnpm.

```sh
pnpm --dir web build
cargo build --release
LIBRIS_DATA_DIR=./data ./target/release/libris-server
```

## Configuration

| Variable | Default | Purpose |
| --- | --- | --- |
| `LIBRIS_DATA_DIR` | `./data` | Directory for the database, books and covers |
| `LIBRIS_BIND` | `127.0.0.1:8080` | Address the server listens on; `0.0.0.0:8080` inside a container |
| `LIBRIS_WEB_DIR` | `./web/dist` | Directory with the built web client |
| `LIBRIS_MAX_UPLOAD_MB` | `256` | Largest accepted EPUB upload |
| `RUST_LOG` | `info` | Log filter |

## Offline reading and HTTPS

The offline features (Service Worker cache, pinned books, write queue) need a
**secure context**: `https://` or `http://localhost`. They do not work on a
plain `http://192.168.x.x` address. Use the Caddy setup above, or a local SSH
tunnel to `localhost`, so the browser registers the Service Worker and can
persist data.

To make books available offline:

- Books you open are cached automatically (the 30 most recent books and 60
  covers).
- Use **Pin for Offline** on a book card menu, the book page or the reader
  toolbar to keep it until you unpin it. Pinned books are never evicted
  automatically.
- Progress, highlights, bookmarks, book status and settings made while offline
  are queued in the browser and replayed when the connection returns. The
  sidebar footer shows **Online**, **Offline · N to sync**, or failed writes
  you can retry or discard.
- **Settings → Offline Storage** shows how much space pinned books and the
  automatic cache use and lets you clear either.

## Upgrading

Replace the binary or image. The server applies database migrations on
startup. Back up the data directory before upgrading.

## Backups

See [backup.md](backup.md).

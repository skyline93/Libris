# Libris

> A self-hosted, local-first ebook reader with a Rust server and a web client.

## Table of Contents

- [Background](#background)
- [Install](#install)
- [Usage](#usage)
- [Development](#development)
- [Contributing](#contributing)
- [License](#license)

## Background

Libris is a personal ebook library and reader. The server owns the data: books,
metadata, reading progress and annotations live in an SQLite database and a
book directory on your own machine. The web client renders EPUB books in the
browser and keeps working offline for books you have cached.

The interface follows Apple Books.

What works today: importing EPUB files into a server-owned library (streamed
upload, SHA-256 deduplication, metadata, cover and table of contents), a reader
that paginates the book with its table of contents, appearance settings and
saved reading progress, annotations — bookmarks, five-colour highlights and
notes, with Markdown or JSON export — cross-book full-text search that jumps to
the matching chapter, library sorting, status filters and collections, a
Reading Now shelf with a daily reading goal, a book detail page, and offline
reading and writing: the app shell and opened books are cached, books can be
pinned for offline use, and progress, annotations, reading time, book status
and settings made offline are queued and replayed when the connection returns.

Planned: optional AI assistance and a notes library export.

Architecture notes, design decisions and reference material are kept in
`docs/decisions/`, which is not tracked in this repository.

## Install

Requirements: a recent Rust toolchain (see `rust-version` in `Cargo.toml`) and,
for the web client, Node.js 22 or later with pnpm.

```sh
git clone --recurse-submodules git@github.com:skyline93/Libris.git
cd Libris
pnpm --dir web install
```

The reading engine, [foliate-js](https://github.com/johnfactotum/foliate-js), is
pinned as a git submodule under `vendor/foliate-js`.

## Usage

Build the web client, then start the server:

```sh
pnpm --dir web build
cargo run --release
```

The server listens on `127.0.0.1:8080` and serves the built client at `/`. Data
is written to `./data` unless `LIBRIS_DATA_DIR` says otherwise.

| Variable | Default | Purpose |
| --- | --- | --- |
| `LIBRIS_DATA_DIR` | `./data` | Directory for the database, books and covers |
| `LIBRIS_BIND` | `127.0.0.1:8080` | Address the server listens on |
| `LIBRIS_WEB_DIR` | `./web/dist` | Directory with the built web client |
| `LIBRIS_CANONICAL_ORIGIN` | (unset) | Origin the browser must use; page navigations on other hostnames redirect to it |
| `LIBRIS_FEATURES_AI` | (off) | Expose the assistant endpoints; also requires an endpoint below |
| `LIBRIS_LLM_BASE_URL` | (unset) | OpenAI-compatible endpoint, for example `http://127.0.0.1:11434/v1`; unset keeps AI off |
| `LIBRIS_LLM_MODEL` | (required with a base URL) | Default model name |
| `LIBRIS_LLM_MODEL_FAST` / `_MID` / `_STRONG` | default model | Per-role overrides |
| `LIBRIS_LLM_API_KEY` | (unset) | Bearer key for the endpoint |
| `LIBRIS_EMBED_BASE_URL` | LLM base URL | Embedding endpoint |
| `LIBRIS_EMBED_MODEL` | `bge-m3` | Embedding model |
| `LIBRIS_EMBED_API_KEY` | (unset) | Bearer key for the embedding endpoint |
| `RUST_LOG` | `info` | Log filter |

For frontend development, run `pnpm --dir web dev`; Vite proxies `/api` to the
server on port 8080.

When the assistant is enabled, it can read a book before answering about it.
Build the knowledge layer from a terminal, against the running server:

```sh
libris process --book <book-id> --estimate          # cost, in calls and tokens
libris process --book <book-id> --base-url http://127.0.0.1:8080 --token <token>
libris process --book <book-id> --base-url http://127.0.0.1:8080 --token <token> --force
libris storymap --book <book-id> --base-url http://127.0.0.1:8080 --token <token>
```

`libris storymap` writes chapter maps and entity cards for the active version;
the assistant uses their passages as context, never as evidence.

The build writes `data/kb/<book>/<version>/` and switches the active version
only after the snapshot is complete; the previous version keeps serving until
then. A token needs the `ai` scope.

## Deployment

A multi-stage `Dockerfile` and a `docker-compose.yml` with Caddy (automatic
HTTPS and HTTP/2) are included:

```sh
LIBRIS_DOMAIN=books.example.com docker compose up -d --build
```

Offline features need HTTPS or `localhost` so the browser can register the
Service Worker. See [docs/deploy.md](docs/deploy.md) for the Docker setup,
reverse proxy, configuration and offline behaviour, and
[docs/backup.md](docs/backup.md) for backing up and restoring the data
directory.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

pnpm --dir web lint
pnpm --dir web typecheck
pnpm --dir web test
```

Continuous integration runs the same checks, plus
[commitlint](https://commitlint.js.org/) on pull request commits and
[cargo-deny](https://embarkstudios.github.io/cargo-deny/) for dependency
licenses.

### Knowledge-layer engines

What `libris process` builds for a book (entities, relations, vectors and the
story map) is stored per snapshot version. By default it is kept in JSON files
and searched in memory, which needs nothing beyond the Rust toolchain. Two
optional Cargo features keep it in embedded databases instead; both engines
pass the same contract tests as the default one.

| Feature | Engine | Adds to a build |
| --- | --- | --- |
| `backend-lbug` | the graph in [Ladybug](https://github.com/LadybugDB/ladybug) (`lbug`) | a C++ toolchain and OpenSSL 3 |
| `backend-lance` | the vectors in [LanceDB](https://lancedb.com/) (`lancedb`) | a large Rust dependency tree: minutes and gigabytes of build output |

```sh
cargo build --release --features backend-lbug,backend-lance
```

`backend-lance` is the one place where the dependency tree leaves the
permissive-only rule: `lancedb` pulls in `option-ext` (MPL-2.0) through
`lance-index -> dirs -> dirs-sys`. `deny.toml` records it as the single
exception.

A snapshot is read back with the engine that wrote it. A server built without
a feature keeps reading snapshots the default engines wrote and sees an empty
knowledge layer for snapshots it cannot open; rebuild those with
`libris process --book <book-id> --base-url <url> --token <token>`.

`lbug` links a prebuilt Ladybug library that its build script downloads from
the project's GitHub releases. Set `LBUG_VERSION` to the version of the crate
in `server/Cargo.toml` so that the library matches the headers the crate was
written against; CI does. To compile the library from the source the crate
carries instead, set `LBUG_BUILD_FROM_SOURCE=1`. On macOS with Homebrew that
also needs `OPENSSL_ROOT_DIR` and `CMAKE_PREFIX_PATH` to point at `openssl@3`.

## Contributing

Follow GitHub Flow: branch from `main`, open a pull request, and merge only when
every check passes. Commit messages follow
[Conventional Commits](https://www.conventionalcommits.org/); versions follow
[Semantic Versioning](https://semver.org/). Write comments, documentation and
commit messages in English. Agent rules live in `.agents/rules/`.

## License

[MIT](LICENSE) © Libris contributors

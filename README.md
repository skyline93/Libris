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

The interface follows Apple Books, and the reading engine is
[foliate-js](https://github.com/johnfactotum/foliate-js).

What works today is the project skeleton: the server serves a health endpoint,
a client configuration endpoint and the (currently empty) library listing from
a migrated SQLite database, and the web client shows the library, notes and
settings pages.

Planned, in order: EPUB import, the reader, annotations, search, offline
reading and writing, then optional AI assistance and a notes export.

Architecture notes, design decisions and reference material are kept in
`docs/decisions/`, which is not tracked in this repository.

## Install

Requirements: a recent Rust toolchain (see `rust-version` in `Cargo.toml`) and,
for the web client, Node.js 22 or later with pnpm.

```sh
git clone git@github.com:skyline93/Libris.git
cd Libris
pnpm --dir web install
```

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
| `RUST_LOG` | `info` | Log filter |

For frontend development, run `pnpm --dir web dev`; Vite proxies `/api` to the
server on port 8080.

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

## Contributing

Follow GitHub Flow: branch from `main`, open a pull request, and merge only when
every check passes. Commit messages follow
[Conventional Commits](https://www.conventionalcommits.org/); versions follow
[Semantic Versioning](https://semver.org/). Write comments, documentation and
commit messages in English. Agent rules live in `.agents/rules/`.

## License

[MIT](LICENSE) © Libris contributors

# AGENTS.md

Instructions for AI agents working in this repository.

## Rules

Read and follow both rule files before changing anything:

- `.agents/rules/general.md` — project-agnostic development rules
- `.agents/rules/project.md` — documentation layout for this repository

`.claude` is a symlink to `.agents`, and `CLAUDE.md` symlinks to this file, so
Claude-based tools read the same rules.

## Project

Libris is a self-hosted, local-first ebook reader. A Rust server owns the data
(SQLite plus a book directory on disk) and serves a React web client that renders
EPUB books in the browser.

- `server/` — axum HTTP server, SQLite via rusqlite, migrations under
  `server/src/db/migrate.rs`. The knowledge layer sits behind `server/src/store/`:
  the catalog is SQLite, snapshots are immutable files under `data/kb/`, and
  the graph and vector engines are selected by Cargo feature while the memory
  implementation stays the default.
- `web/` — Vite, React, react-router, TanStack Query, zustand, Biome.
  The reader lives in `web/src/reader/`; `FoliateView` is the only file that
  talks to the engine directly.
- `evals/` — `libris-eval`, the evaluation harness. It is a separate crate and
  workspace, so it stays out of the server binary; run it with
  `cargo run --manifest-path evals/Cargo.toml -- components`.
- `vendor/foliate-js` — the reading engine, pinned as a git submodule. Clone
  with `--recurse-submodules` and bump the pin deliberately.
- `docs/` — public project documentation only. Design and process documents go
  in `docs/decisions/`, which is not tracked.

## Commands

| Task | Command |
| --- | --- |
| Format | `cargo fmt --all` |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` |
| Test server | `cargo test --workspace` |
| Run server | `cargo run` |
| Install web deps | `pnpm --dir web install` |
| Web lint | `pnpm --dir web lint` |
| Web typecheck | `pnpm --dir web typecheck` |
| Web test | `pnpm --dir web test` |
| Web dev server | `pnpm --dir web dev` |
| Web build | `pnpm --dir web build` |
| Eval tests | `cargo test --manifest-path evals/Cargo.toml` |
| Component evals | `cargo run --manifest-path evals/Cargo.toml -- components` |

The server serves `web/dist` at `/` and the JSON API under `/api`.

## Working agreement

- Branch from `main`, open a pull request, and let CI decide when it is ready.
- Commit messages follow Conventional Commits; commits and pull request titles
  are checked by commitlint in CI.
- Keep the server a single binary and avoid new layers unless they earn their
  place. Prefer an established crate or package over a home-grown module.
- Dependencies must be permissively licensed (MIT, Apache-2.0, BSD, ISC, Zlib).
  No GPL, AGPL, LGPL or MPL dependencies. The one recorded exception is
  `option-ext` (MPL-2.0), reached through the optional `backend-lance`
  feature; see `deny.toml`.
- Schema migrations carry stable string ids in `server/src/db/migrate.rs`:
  `main` uses `m001`–`m099`, long-lived branches reserve `m100`–`m199`. A
  merged migration is never renumbered, and the registry stays sorted.
- The client owns rendering and interaction; the server is the source of truth
  for books, metadata, annotations and progress.
- No telemetry. Never call a third-party service implicitly: every inference
  endpoint (LLM or embedding) must be explicitly configured by the user, and
  local endpoints are the recommended default.

## Design references

The design documents under `docs/decisions/` describe the target architecture:
Rust server, web client, EPUB-only in v1, offline read and write, UI aligned
with Apple Books. Consult them before implementing a feature; update them when a
decision changes.

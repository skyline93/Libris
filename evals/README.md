# libris-eval

Evaluation harness for the Libris reading assistant. It is a separate crate
with its own workspace, so it never becomes part of the server binary.

## Background

The assistant is only useful if its answers are grounded, cited and free of
spoilers. This harness measures those properties in two layers:

- **Component evaluations** run in process against the server library. They
  need no model and no network, and they gate every change: quote validation,
  passage layout, spoiler containment across both retrieval paths, and the
  tool contract.
- **End-to-end runs** ask every question of a set through the public
  `libris ask` command against a throwaway server, grade each answer by code
  (citation resolves, quote is verbatim, passage is not beyond the position)
  and write a blind packet for human judgement.
- **Cassettes** record model exchanges by prompt hash so a run can be replayed
  without a model. Replay is exact: an unseen prompt or text fails the run
  instead of being answered by something else.
- **Question sets** are JSON Lines files holding questions, the reading
  position they are asked at, the facts an answer must cover, the verbatim
  evidence, and the phrases an answer at that position must never contain. The
  checker validates the questions against the book itself, so wrong gold data
  is caught before it is graded.

Results are written to `reading/runs/<label>/`: `components.json` or
`answers.jsonl`, `report.md`, `manifest.json`, and for an end-to-end run the
blind `packet.md`, its key and a ratings template. The manifest records the commit, whether the
tree was dirty, and the hash of every set.

## Install

The harness needs the same Rust toolchain as the server. Nothing else is
required for the component evaluations.

## Usage

Run from the repository root:

```sh
cargo run --manifest-path evals/Cargo.toml -- check-sets
cargo run --manifest-path evals/Cargo.toml -- components --out local
cargo run --manifest-path evals/Cargo.toml -- stats
cargo run --manifest-path evals/Cargo.toml -- manifest
cargo run --manifest-path evals/Cargo.toml -- run --set dev \
  --cassettes evals/reading/cassettes/eval-story-dev.json --out local-dev
```

- `check-sets` validates `reading/sets/*.jsonl` against the books in
  `reading/fixtures/`.
- `components` runs the deterministic evaluations and fails when an acceptance
  threshold is missed: `citation_valid_rate >= 0.99`, no altered quote is
  accepted, and no passage beyond the reader's position is ever retrieved.
- `stats` prints reference values of the sign test and Cohen's kappa, the two
  statistics the acceptance rules use.
- `snapshot-tools` rewrites `reading/gold/tools.json` after a deliberate change
  to a tool declaration.
- `run` starts a server, imports the set's book, moves the reader to each
  question's position and asks through `libris ask`. It needs a server binary:
  build one with `cargo build --bin libris-server` or set `LIBRIS_SERVER_BIN`.
  It fails when a question gets no answer, when a prompt is missing from the
  cassette, when anything beyond the position is cited, or when the citation
  validity rate is under 0.99.
- `compare` runs a sign test on key facts between two `answers.jsonl` files, and
  `kappa` measures agreement between two ratings files.

### Cassettes

`reading/cassettes/eval-story-dev.json` and `eval-story-spoiler.json` were
recorded against `libris-eval scripted`, a deterministic stand-in that is not
a model: its answers say nothing about model quality. They exist so CI can
exercise the whole path without a model or a network. Record a real cassette
against your own endpoint:

```sh
cargo run --manifest-path evals/Cargo.toml -- run --set dev \
  --record evals/reading/cassettes/my-endpoint-dev.json \
  --upstream http://127.0.0.1:11434/v1 --out record-dev
```

A cassette is tied to the prompts the server sends, so it must be re-recorded
after a change to retrieval, prompts or the splitting of passages. A run
reports every prompt it could not find.

Run the tests with `cargo test --manifest-path evals/Cargo.toml`.

## Contributing

Question sets are data, not code: add one JSON object per line and run
`check-sets`. A new evaluation belongs in `src/components/` and must stay
deterministic; anything that needs a model belongs in the end-to-end runner
instead.

## License

MIT, as the rest of Libris.

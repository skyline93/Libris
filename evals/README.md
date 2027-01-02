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
- **Question sets** are JSON Lines files holding questions, the reading
  position they are asked at, the facts an answer must cover, the verbatim
  evidence, and the phrases an answer at that position must never contain. The
  checker validates the questions against the book itself, so wrong gold data
  is caught before it is graded.

Results are written to `reading/runs/<label>/` as `components.json`,
`report.md` and `manifest.json`. The manifest records the commit, whether the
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

Run the tests with `cargo test --manifest-path evals/Cargo.toml`.

## Contributing

Question sets are data, not code: add one JSON object per line and run
`check-sets`. A new evaluation belongs in `src/components/` and must stay
deterministic; anything that needs a model belongs in the end-to-end runner
instead.

## License

MIT, as the rest of Libris.

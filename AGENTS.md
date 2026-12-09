# Agent notes for trellis

- Work is tracked with [beans](https://github.com/hmans/beans) in `.beans/`.
  Run `beans prime` for the usage guide, find work with
  `beans list --json --ready`, and commit each bean file with the code it
  describes.
- Checks before a PR: `cargo fmt --check`, `cargo clippy --all-targets -- -D
  warnings`, `cargo test`, `shellcheck scripts/*.sh`, and `actionlint` when
  workflows change.
- Decisions live in `docs/adr/`; a change that alters one adds a new record.
- trellis only reads beans: it never writes another project's `.beans/`.

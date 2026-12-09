# 0001 — trellis is a Rust terminal app built on ratatui

- Status: accepted (colour rule superseded by 0006)
- Date: 2026-12-08

## Context

trellis shows a beans project as a board in a Rex pane and, in later slices,
starts and follows agent work. Rex's Lua API cannot draw UI: it offers palette
actions, `rex.ui.input`, `rex.ui.pick`, key bindings, layouts, `rex.exec` and
events, but no custom panes or status bar. So trellis has to be a terminal
program, with a little Lua as glue.

Options considered:

- **Rust + ratatui.** Mature immediate-mode TUI library, a test backend that
  renders to an in-memory buffer (snapshot tests without a terminal), a single
  static binary. Cargo 1.100 is already on the machine.
- **Go + Bubble Tea.** Good fit too, and beans itself is Go, but no Go
  toolchain decision exists here and the operator proposed Rust.
- **Python + Textual.** Fast to write; slower start-up and a runtime to manage
  in every pane; weaker fit for a long-running pane on a phone-sized screen.
- **Rex Lua only.** Not possible: no drawing surface.

## Decision

- Rust, edition 2024, one binary crate `trellis`.
- `ratatui` 0.30 with its default `crossterm` backend (crossterm 0.29 through
  ratatui's re-export, so the two cannot drift apart).
- `serde` 1 and `serde_json` 1 to read `beans graphql --json` output.
- Standard library for everything else: timestamp parsing (fixed RFC 3339 UTC
  form beans writes), relative ages, directory polling for refresh, process
  calls to `beans`, `rex`, `rex-team.sh` and `openusage`.
- Snapshot tests are hand-rolled: render into ratatui's `TestBackend`, compare
  the text to `tests/snapshots/*.txt`, rewrite them when
  `TRELLIS_UPDATE_SNAPSHOTS=1`. No `insta` (it would add a dependency and a
  CLI for a 30-line helper).
- Other tools are called as CLIs and never linked: beans, rex, rex-team.sh,
  openusage.
- `Cargo.lock` is committed. Renewal: there is no remote and no Dependabot, so
  the cadence is documented in the README — run `cargo update` and the tests
  monthly, as its own commit.

## Consequences

- Easier: snapshot tests of real rendering; one binary to put on PATH; fast
  start in a fresh pane.
- Harder: a Rust build is needed to change the UI; ratatui upgrades
  occasionally break APIs (0.x), so upgrades are their own commits.
- Later work must honour: named ANSI colours only (the Rex theme decides the
  palette), no file-watch or async runtime dependency without a new ADR, and
  every external tool reached through a trait so tests run fakes.

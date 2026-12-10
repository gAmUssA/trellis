# 0014 — Bean bodies as Markdown with pulldown-cmark

- Status: accepted
- Date: 2026-12-10

## Context

The bean view shows a bean's body, and cards show how much of its checklist
is ticked. Bodies are Markdown written by people and agents: headings, nested
lists, task lists (`- [x]`), code fences, links, tables. Options considered:

- **A hand-written line parser.** No dependency, but nested lists, fences and
  lazy continuation lines are where line parsers go wrong, and a `- [x]`
  inside a fence would count as a ticked box.
- **`pulldown-cmark` 0.13.6.** The CommonMark pull parser most Rust tools use;
  task lists, strikethrough and tables are opt-in `Options`. With
  `default-features = false` it adds itself, `unicase` and `memchr`, and no
  HTML writer or CLI.
- **A ratatui Markdown widget crate.** Fewer lines here, but they bring their
  own styling and wrapping, and trellis needs the true wrapped line count to
  clamp scrolling.

Bodies also need fetching. ADR 0002's query left them out; fetching one on
open would mean a process call per selection.

## Decision

Depend on `pulldown-cmark` 0.13.6 without default features. `src/markdown.rs`
turns its events into ratatui lines and wraps them itself, with hanging
indents for list items; the same parser counts checklist items, so the card
and the view always agree. The board query asks for `body` too: it runs only
when a file under `.beans/` changes, so bodies cost nothing between changes.

## Consequences

- Easier: correct nesting and fences, and one source for rendering and
  counting. The view opens instantly and follows the selection.
- Harder: every reload carries every body; a project with very large bodies
  pays for them on each change, not on each open.
- Later work must honour: Dependabot keeps the pin current; new Markdown
  features are turned on through `Options` in `src/markdown.rs`, and the
  renderer handles every event it can receive.

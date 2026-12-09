# 0002 — Read beans through `beans graphql --json`

- Status: accepted
- Date: 2026-12-08

## Context

trellis needs every bean's status, type, priority, parent and blocking links.
Three ways to get them:

- **Parse `.beans/*.md` directly.** Fast, no process call, but it couples
  trellis to the file format (front-matter keys such as `blocked_by`,
  `parent`, `tags`) and to beans' config search (`.beans.yml`, custom paths).
- **`beans list --json --full`.** Stable CLI output, but it carries `parent`
  only; blocking links and tags are missing.
- **`beans graphql --json`.** The CLI's query interface returns every field,
  including `blockingIds`, `blockedByIds`, `parentId` and `tags`, in one call.
  `--json` turns off colour (without it the output carries ANSI codes even
  through a pipe).

## Decision

trellis reads beans only through `beans graphql --json '<query>'`, run with
the project directory as the working directory so beans finds `.beans.yml`
itself. The query and the fields trellis depends on live in `src/source.rs`.
Writes (slice 2 onward, for status changes on dispatch) also go through the
CLI, with `--if-match <etag>`. trellis never writes `.beans/` files itself.

## Consequences

- Easier: beans owns parsing and config resolution; relationships come free.
- Harder: one process call per refresh (tens of milliseconds); trellis depends
  on beans 0.4's GraphQL schema.
- Later work must honour: a contract test runs the real CLI against
  `tests/fixtures/sample`, so a schema change shows up as a failing test, not
  a blank board.

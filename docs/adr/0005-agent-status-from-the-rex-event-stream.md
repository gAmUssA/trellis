# 0005 — Agent status from the Rex event stream

- Status: accepted
- Date: 2026-12-08

## Context

Cards show each agent's live state, and beans whose agent waits on the user
move to NEEDS YOU. Agents report their state with the Program Status Protocol
(OSC 7501); Rex keeps the records per block. Two ways to read them:

- **Poll** `program_status` on every agent block each second. Simple, but every
  `rex` CLI call shows up as a client connecting and leaving in the session's
  event log (seen while recording fixtures), and changes land up to a second
  late.
- **Stream** `rex events -s SESSION --json` and apply
  `program_status_changed` / `program_status_removed` block events, plus
  `block_closed` and view changes. Changes land at once; one long-lived
  connection.

## Decision

- trellis runs one `rex events` child process per board, read on a thread,
  parsed into `RexEvent`s (`src/status.rs`), and applied on the UI loop.
- Agent tabs are listed (labels, ADR 0003) and their current records read with
  `program_status` at start, on view changes, on `r`, and after the stream
  restarts.
- If the stream ends, trellis polls each second and retries the stream every
  10 seconds. If Rex cannot be read, the last known agents stay and the footer
  says agents are unknown; unknown is never shown as idle.
- A card shows one status: a record that needs the user wins, then the root
  record, then the newest. Unknown states read as idle and unknown kinds as
  missing, as the protocol asks.
- The event parser is tested on events recorded from a real Rex session
  (`tests/fixtures/rex/events.jsonl`).

## Consequences

- Easier: immediate status; the NEEDS YOU section and `n` follow the agents
  without trellis polling them.
- Harder: a child process and a thread to manage; event shapes are Rex's
  (`api_revision` 37 here) and may change.
- Later work must honour: status is read, never inferred from screen text, and
  a missing record means no status, not idle.

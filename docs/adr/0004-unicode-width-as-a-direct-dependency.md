# 0004 — unicode-width as a direct dependency

- Status: accepted
- Date: 2026-12-08

## Context

ADR 0001 said the standard library covers everything beyond ratatui and serde.
Slice 1 needs the display width of titles to truncate them with `…`: a CJK
character takes two columns, and the Rust standard library has no
display-width function. Hand-written width tables go stale with Unicode.

## Decision

Depend on `unicode-width` 0.2.3 directly. ratatui already depends on the same
version, so the build gains no new crate; the lock file keeps the two in step.

## Consequences

- Easier: correct truncation and alignment for wide characters, tested with a
  Japanese title in the fixture.
- Later work must honour: when ratatui moves to a new `unicode-width`, move
  this pin with it in the same commit, so only one version is built.

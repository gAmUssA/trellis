---
# trellis-dg5a
title: EventStream::spawn panics on an empty command
status: completed
type: bug
priority: normal
created_at: 2026-12-09T01:30:54Z
updated_at: 2026-12-24T04:53:03Z
---

From the rust review (#3). src/rex.rs indexes argv[0]; use split_first and return an io error.

## Summary of Changes

EventStream::spawn uses split_first and returns an InvalidInput error for an empty command. The new test panicked on the old code.

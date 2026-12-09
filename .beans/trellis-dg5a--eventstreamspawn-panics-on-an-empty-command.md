---
# trellis-dg5a
title: EventStream::spawn panics on an empty command
status: todo
type: bug
created_at: 2026-12-09T01:30:54Z
updated_at: 2026-12-09T01:30:54Z
---

From the rust review (#3). src/rex.rs indexes argv[0]; use split_first and return an io error.

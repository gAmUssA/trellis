---
# demo-t5e0
title: "Snapshot tests at 40 and 120 columns"
status: todo
type: task
priority: high
created_at: 2026-11-15T09:00:00Z
updated_at: 2026-12-06T12:00:00Z
parent: demo-m1a0
---

Snapshot the board so a layout change shows up in review.

## Checklist

- [x] Fixed clock and fixture project
- [x] 40 and 120 column frames
- [ ] Detail panel frames
  - [ ] narrow
- [ ] Re-record with `TRELLIS_UPDATE_SNAPSHOTS=1`

```sh
cargo test --test render
```

See [the TestBackend docs](https://docs.rs/ratatui) for **details**.

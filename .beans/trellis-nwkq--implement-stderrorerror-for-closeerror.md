---
# trellis-nwkq
title: Implement std::error::Error for CloseError
status: todo
type: task
priority: low
created_at: 2026-12-09T01:30:54Z
updated_at: 2026-12-09T01:30:54Z
---

From the rust review (#4). CloseError has Display but not Error, unlike the crate's other error types (C-GOOD-ERR).

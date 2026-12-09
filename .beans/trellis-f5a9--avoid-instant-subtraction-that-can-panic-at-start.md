---
# trellis-f5a9
title: Avoid Instant subtraction that can panic at start-up
status: todo
type: bug
created_at: 2026-12-09T01:30:54Z
updated_at: 2026-12-09T01:30:54Z
---

From the rust review (#2). main.rs sets last_poll and last_stream_try to Instant::now() - POLL / - RETRY, which panics when the monotonic clock reads less than that (clippy unchecked_duration_subtraction). Use Option<Instant> as last_usage does.

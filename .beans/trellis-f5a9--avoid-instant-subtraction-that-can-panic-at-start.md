---
# trellis-f5a9
title: Avoid Instant subtraction that can panic at start-up
status: completed
type: bug
priority: normal
created_at: 2026-12-09T01:30:54Z
updated_at: 2026-12-24T04:53:03Z
---

From the rust review (#2). main.rs sets last_poll and last_stream_try to Instant::now() - POLL / - RETRY, which panics when the monotonic clock reads less than that (clippy unchecked_duration_subtraction). Use Option<Instant> as last_usage does.

## Summary of Changes

last_poll and last_stream_try are Option<Instant>, as last_usage is. The clippy lint unchecked_time_subtraction, now on in Cargo.toml, flagged both lines before the fix and keeps the pattern out.

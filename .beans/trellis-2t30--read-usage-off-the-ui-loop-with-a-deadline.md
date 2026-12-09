---
# trellis-2t30
title: Read usage off the UI loop with a deadline
status: completed
type: bug
priority: normal
created_at: 2026-12-09T00:52:06Z
updated_at: 2026-12-09T01:21:44Z
---

The usage read (the lead's board, or openusage) runs once a minute on the UI loop with no deadline of trellis's own; a hanging lead would freeze the screen. Move it to a thread with a timeout, keeping unknown-on-failure.

## Summary of Changes

usage::Poller runs each read (the lead's board or openusage) on a thread of its own, one at a time. A read past USAGE_DEADLINE (20 s) reports unknown once, with Source::Unanswered, and EVENTS logs it; no second read starts while one hangs. Proven live: with an openusage that sleeps 60 s, trellis drew the board and took j within 4 s, and at 23 s the strip read 'unknown · usage read took over 20 s'.

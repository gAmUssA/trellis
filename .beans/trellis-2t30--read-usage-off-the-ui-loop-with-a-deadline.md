---
# trellis-2t30
title: Read usage off the UI loop with a deadline
status: todo
type: bug
created_at: 2026-12-09T00:52:06Z
updated_at: 2026-12-09T00:52:06Z
---

The usage read (the lead's board, or openusage) runs once a minute on the UI loop with no deadline of trellis's own; a hanging lead would freeze the screen. Move it to a thread with a timeout, keeping unknown-on-failure.

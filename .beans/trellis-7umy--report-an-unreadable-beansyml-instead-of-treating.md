---
# trellis-7umy
title: Report an unreadable .beans.yml instead of treating it as empty
status: completed
type: bug
priority: normal
created_at: 2026-12-09T01:30:54Z
updated_at: 2026-12-24T04:53:03Z
---

From the rust review (#5). Project::discover reads the config with unwrap_or_default, so a permission or encoding error silently falls back to the default path and prefix. Return a SourceError naming the file.

## Summary of Changes

Project::discover returns SourceError::BadConfig with the file and the read error. The new test failed on the old code. Checked live in Rex: the error panel names the file, and fixing it then pressing r loads the board.

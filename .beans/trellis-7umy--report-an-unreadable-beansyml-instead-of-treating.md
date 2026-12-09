---
# trellis-7umy
title: Report an unreadable .beans.yml instead of treating it as empty
status: todo
type: bug
created_at: 2026-12-09T01:30:54Z
updated_at: 2026-12-09T01:30:54Z
---

From the rust review (#5). Project::discover reads the config with unwrap_or_default, so a permission or encoding error silently falls back to the default path and prefix. Return a SourceError naming the file.

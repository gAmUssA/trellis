---
# trellis-93vc
title: Release 0.5.0
status: completed
type: task
priority: normal
created_at: 2026-12-25T20:29:08Z
updated_at: 2026-12-25T20:34:38Z
---

- [x] Version bump merged, CI green on main
- [x] Tag v0.5.0; four archives published and matching their checksums
- [x] Homebrew formula pushed; tap CI green

## Summary

Merged as #30 and tagged v0.5.0 at 9ed3006. Release run 51844082680 published four archives and their checksums; all four matched, and the Apple Silicon binary printed 0.5.0. Its bump-tap job pushed formula commit adceca7, and tap run 51844236689 installed it on macOS 15 and Ubuntu 24.04 and ran `trellis rex-snippet` from the installed copy.

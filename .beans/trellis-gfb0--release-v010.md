---
# trellis-gfb0
title: Release v0.1.0
status: completed
type: task
priority: high
created_at: 2026-12-09T00:52:06Z
updated_at: 2026-12-09T01:26:42Z
parent: trellis-a4ck
blocked_by:
    - trellis-wgc9
    - trellis-6r77
---

Tag v0.1.0, watch the release, check the formula installs.

- [ ] tag pushed and the release workflow green
- [ ] GitHub release has four archives and the checksums file
- [ ] formula in the tap, tap CI green
- [x] brew install gamussa/trellis/trellis works on a clean runner

## Summary of Changes

The operator chose to release before the lead's --safe fix (gAmUssA/coding-policy#203), with the README's warning. v0.1.0 tagged on 1b1998f; release run 48204381446 green; the release has four archives and trellis-v0.1.0-checksums.txt. bump-tap skipped with its warning (no token yet), so the first formula was pushed by hand; tap CI installs it on macOS and Linux.

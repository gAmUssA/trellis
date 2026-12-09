---
# trellis-wgc9
title: Prove the release workflow with a dry run
status: completed
type: task
priority: high
created_at: 2026-12-09T00:52:00Z
updated_at: 2026-12-09T00:52:34Z
parent: trellis-a4ck
---

release.yml has never run, and its artifact actions moved two majors. Run it by hand (workflow_dispatch) and watch all four targets build and package.

- [x] dry run green on all four targets

## Summary of Changes

Run 48199729410 (workflow_dispatch on main c9afab5): check and the four builds green, release and bump-tap skipped as designed.

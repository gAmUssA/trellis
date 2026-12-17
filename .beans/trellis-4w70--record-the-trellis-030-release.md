---
# trellis-4w70
title: Record the Trellis 0.3.0 release
status: completed
type: task
priority: normal
created_at: 2026-12-17T06:01:40Z
updated_at: 2026-12-17T06:04:47Z
---

Ship the Rex rounds view merged in #20.

- [x] Verify the tagged source and the local Rex dashboard.
- [x] Publish v0.3.0 and check the four archives and checksums.
- [x] Verify the formula and tap CI.

## Summary of Changes

Tagged 7a89e15 as v0.3.0 after 163 tests passed. Release run 49988502395 published four archives and their checksums. All four matched. The Rex launcher and downloaded Apple Silicon binary both displayed recorded rounds. Tested the local view at 40 and 120 columns.

The tap formula at 354c215 matches the published checksums. Tap run 49988706757 installed and tested the formula on macOS and Linux.

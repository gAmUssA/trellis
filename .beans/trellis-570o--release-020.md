---
# trellis-570o
title: Release 0.2.0
status: completed
type: task
priority: normal
created_at: 2026-12-10T05:36:17Z
updated_at: 2026-12-10T05:41:48Z
---

Ship teams by default (#14), the bean detail view (#15) and the tree view (#16) to brew users.

- [x] Bump Cargo.toml to 0.2.0 in a PR, merge on green
- [x] Tag v0.2.0, release workflow green, assets verified
- [x] Tap formula updated, tap CI green
- [x] brew-installed trellis reports 0.2.0

## Summary of Changes

- #17 bumped the version; tag v0.2.0 on 4b797a0.
- Release run 48481066164 green: four targets built, release published with 4 archives and checksums.
- bump-tap skipped (no HOMEBREW_TAP_TOKEN, trellis-sa2l); the formula was written with scripts/formula.sh and pushed by hand as 0f56a83.
- Tap CI run 48481303121 installed and tested 0.2.0 on macOS 15 and Ubuntu 24.04; trellis --version prints 0.2.0.

---
# trellis-6r77
title: Create the homebrew-trellis tap
status: completed
type: task
priority: high
created_at: 2026-12-09T00:52:00Z
updated_at: 2026-12-09T01:26:41Z
parent: trellis-a4ck
blocked_by:
    - trellis-wgc9
---

gAmUssA/homebrew-trellis, a tap of its own as WorkSync has (ADR 0011). Its CI installs and tests the formula on macOS and Linux.

- [ ] repo with README and the formula test workflow
- [ ] first formula from scripts/formula.sh and the release checksums
- [ ] tap CI green

## Summary of Changes

gAmUssA/homebrew-trellis is public with a README and a test workflow that installs and tests the formula on macOS 15 and Ubuntu 24.04. Formula/trellis.rb for 0.1.0 came from scripts/formula.sh and the release checksums; tap CI run 48204682107 green (trellis --version 0.1.0, share/trellis has trellis.lua and fake-agent.sh). The token for automatic bumps moved to trellis-sa2l.

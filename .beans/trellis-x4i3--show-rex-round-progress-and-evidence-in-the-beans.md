---
# trellis-x4i3
title: Show Rex round progress and evidence in the Beans board
status: completed
type: feature
priority: normal
created_at: 2026-12-16T14:28:34Z
updated_at: 2026-12-16T14:40:53Z
---

Use the existing read-only team board feed for stage, check and decision detail, repairs, release status and Needs You at terminal widths.

## Summary of Changes

Added the read-only R view, matched round evidence on bean cards and in detail, and Needs You routing. The existing background poll separates the lead and Trellis state directories. Verified with 163 tests including Rex config, a release build, and local pseudo-terminal runs at 40 and 120 columns against recorded rounds. ADR 0016 explains the join and read-only boundary.

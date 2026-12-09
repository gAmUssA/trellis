---
# trellis-u7al
title: Replace recorded usage figures with synthetic ones
status: completed
type: task
priority: normal
created_at: 2026-12-09T00:52:06Z
updated_at: 2026-12-09T00:55:18Z
parent: trellis-a4ck
---

tests/fixtures/rex-team/board.json, status-2.6.0.json, tests/fixtures/openusage.json and the README screenshot carry the maintainer's real usage percentages and plan name. Swap in synthetic values and update the test literals.

- [ ] fixtures and their tests
- [x] screenshot regenerated

## Summary of Changes

Usage percentages in board.json, status-2.6.0.json and openusage.json are now synthetic (15, 48, 33, 52, 64, 27.5, 8) and every plan name reads Plan; test literals and the usage snapshots follow. The README screenshot was retaken from the synthetic fixture. The first public commit still carries the old figures in history.

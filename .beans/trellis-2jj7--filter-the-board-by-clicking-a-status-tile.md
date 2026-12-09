---
# trellis-2jj7
title: Filter the board by clicking a status tile
status: completed
type: feature
priority: normal
created_at: 2026-12-09T01:08:57Z
updated_at: 2026-12-09T01:12:32Z
---

Clicking IN PROGRESS, UP NEXT, BLOCKED, DRAFT or DONE in the counts row shows only that section; clicking it again (or a key) clears the filter. Keys do the same for keyboard and narrow layouts.

- [ ] filter state in the app, with keys
- [ ] mouse clicks on the tiles
- [ ] tile and footer show the active filter
- [ ] tests: app logic, render snapshot, click hit-testing
- [x] README keys table

## Summary of Changes

Selection gains a section filter: a left click on a count tile (or 1-6) shows only that section, the same tile (or 0, Esc) shows all. The active tile is underlined with a ▾ where it fits and the others dim; the footer says what is shown. The view records each tile's cells every frame for hit-testing; main turns mouse capture on (and off on exit or panic); the wheel moves the selection. Proven with an SGR click in a real Rex pane on the sample project: BLOCKED ▾, only demo-f9i0 shown, second click restores the board.

---
# trellis-v15n
title: 'Hierarchy tree view: milestone → epic → feature/task'
status: completed
type: feature
priority: normal
created_at: 2026-12-10T05:07:40Z
updated_at: 2026-12-10T05:20:35Z
---

A t toggle between status sections and a tree by parent with indent guides and children-done rollups; Enter/focus on a milestone or epic narrows to its subtree. Builds on trellis-x831's checklist counts.

- [x] Tree model in board.rs with rollups and orphan handling, tested
- [x] t toggle and tree rendering (wide and narrow)
- [x] Focus a subtree, breadcrumb, Esc out
- [x] Help + README
- [x] Real Rex check

## Summary of Changes

- `Board::tree`: beans by parent, depth first; containers before leaves, done last; scrapped beans left out; a missing parent makes a root; a parent cycle shows each bean once. Done beans hide unless something under them is open or `z` shows done. Each row carries rails and its children rollup.
- `t` switches views (a section filter or tile click goes back to the status view); `f` focuses the selected bean's branch (a leaf focuses its parent's); `Esc` steps out: open bean, then focus, then filter; `p` selects the parent; Tab jumps between top-level beans.
- Tree rendering wide and narrow: rails before the type glyph, `▾ done/total` children in the DONE column (wide) or the meta line (narrow), the PARENT column dropped since the rails show it, a `▸ only …` line when focused.
- Footer: `t tree` replaces `r refresh` at 120 columns (refresh is automatic; `r` stays in help).
- Tests: 4 tree model unit tests, 3 render tests with snapshots. Checked live in Rex on this repo: tree, done toggle, focus.

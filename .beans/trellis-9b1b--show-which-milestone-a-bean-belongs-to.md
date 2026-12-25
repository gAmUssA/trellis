---
# trellis-9b1b
title: Show which milestone a bean belongs to
status: completed
type: feature
priority: normal
created_at: 2026-12-25T20:19:14Z
updated_at: 2026-12-25T20:20:13Z
---

The tree by parent exists (t), but the status view shows only a parent id and a bean shows only its direct parent.

- [x] Status view: the milestone's name where there is room, and the selected bean's path on the board's edge
- [x] Open bean: every ancestor, top first
- [x] --tree and setup{ tree = true } open in the tree

## Summary

- Cards carry their nearest milestone, through any number of beans. The MILESTONE column shows when the title keeps 28 columns; narrow cards name it after the age, by id when the title does not fit.
- The board's bottom edge shows the selected bean's path in both views, so 120 columns shows it too.
- An open bean lists every ancestor, top first, and survives a parent cycle.
- `--tree` and `setup{ tree = true }` start in the tree; `rex-snippet` prints the option commented out.
- Checked by snapshots at 40, 120 and 170 columns and live in Rex on a three-level project.

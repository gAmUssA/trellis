---
# trellis-t3et
title: Keep PARENT on the board at 120 columns
status: completed
type: feature
priority: normal
created_at: 2026-12-24T04:55:15Z
updated_at: 2026-12-24T04:56:15Z
---

The checklist column from #15 pushed PARENT off the board at 120 columns. Let CHECK give way first; the counts stay in the detail view and the tree.

- [x] PARENT shows at 120 columns when a card has a parent
- [x] CHECK stays where both fit, or where no parent shows anyway

## Summary of Changes

When the board is too narrow for both, the CHECK column goes and PARENT stays; with room for both, or with no parents, nothing changes. A round that needs the user keeps its whole label ("image approval") in the narrower title column.

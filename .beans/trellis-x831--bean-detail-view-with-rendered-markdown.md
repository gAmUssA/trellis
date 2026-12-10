---
# trellis-x831
title: Bean detail view with rendered Markdown
status: completed
type: feature
priority: normal
created_at: 2026-12-10T05:05:44Z
updated_at: 2026-12-10T05:14:57Z
---

Open a bean (Space/o/click) to read its body rendered: headings, lists, code, links; - [x] as ✓ strikethrough, - [ ] as ☐. Header with type/status/priority/tags/parent/blocked-by and a checklist bar. Cards show checklist counts. Bodies come with the board query (ADR 0014).

- [x] Markdown → ratatui lines renderer (pulldown-cmark) with tests
- [x] Fetch bodies with the board query (reloads only on .beans changes)
- [x] Detail panel: open/close/scroll keys and click
- [x] Checklist count on cards
- [x] Help overlay + README keys
- [x] Real Rex check with a screenshot

## Summary of Changes

- `src/markdown.rs`: pulldown-cmark events to wrapped ratatui lines (ADR 0014); `- [x]` reads ✓ and struck through, `- [ ]` ☐; checklist counts from the same parser.
- The board query fetches bodies; cards show `☑ done/total` in a CHECK column (wide) or the meta line (narrow). A board squeezed beside the bean view drops its PARENT column.
- Space/o or a click opens the selected bean: kind, status, title, priority, tags, parent, blockers, children with a done count, checklist bar, body. ^d ^u, PgUp/PgDn and the wheel scroll it; ↑↓ move to the next bean; Esc closes it before clearing a filter. A click never starts a team.
- Fixture beans gained Markdown bodies; snapshots and render tests cover the view at 40 and 120 columns.
- Checked live in Rex: strikethrough arrives as line-through.

---
# trellis-6blg
title: Make teams the default; the stand-in agent moves behind --demo
status: completed
type: feature
priority: normal
created_at: 2026-12-09T01:59:51Z
updated_at: 2026-12-09T02:02:47Z
---

Enter ran the stand-in fake agent unless trellis had --team, which surprised the operator on their own repo. Teams become the default; --demo keeps the stand-in for trying trellis without agents.

- [ ] CLI: team mode by default, --demo for the stand-in, --team still accepted
- [ ] Rex Lua: trellis_board opens teams, trellis_demo the stand-in, trellis_team kept as an alias
- [ ] scripts and tests follow (demo-live uses --demo)
- [ ] README, --help, ADR
- [x] proven in Rex: Enter without flags starts a team (fake lead)

## Summary of Changes

src/cli.rs parses the arguments (tested): teams by default, --demo for the stand-in, --team accepted, both refused. The Rex Lua gains trellis_demo; trellis_board opens teams and trellis_team stays an alias. With no lead installed, Enter names TRELLIS_TEAM_BIN and --demo, and usage reads openusage without a lead-failure note. ADR 0013. Proven: demo-team.sh 130 36 without --team ok; demo-live.sh 130 36 with --demo ok; Enter with TRELLIS_TEAM_BIN missing shows the message.

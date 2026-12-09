---
# trellis-s2u6
title: Give team lead calls a deadline
status: completed
type: bug
priority: high
created_at: 2026-12-09T01:30:54Z
updated_at: 2026-12-09T01:34:13Z
---

From the rust review (#1). CliTeam::run waits on the lead with Command::output() and no deadline, and the UI loop calls it: agent_tabs runs status once per task in the state home on every relist and Enter, and X X runs down and retro. A hung lead freezes the screen.

- [ ] CliTeam::run kills a call past its deadline and reports it as a timeout error
- [ ] test: a lead that hangs fails within the deadline; one that answers still works
- [x] proven live with a hanging lead

## Summary of Changes

CliTeam::run_within runs each lead call in its own process group with a deadline: 5 s for status, board and retro (QUICK_CALL), 60 s for down, 300 s for up, spawn and assign, which run on the start thread. Past it, trellis SIGKILLs the group and returns a timeout error naming the command. team_agents stops asking after the first status timeout in a refresh, so a hung lead costs one deadline per refresh, not one per task. Tests: a hanging lead and its child are killed within the bound (fails without the group kill); an answering lead and its error envelope still read; a refresh asks a hung lead once (fails without the stop). Live: trellis --team against a lead whose status sleeps 60 s with three tasks in its home took j at 8 s. Moving agent_tabs off the UI loop entirely stays open.

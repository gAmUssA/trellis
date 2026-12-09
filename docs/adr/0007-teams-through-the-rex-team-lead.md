# 0007 — Teams through the Rex team lead

- Status: accepted; its project guard is narrowed by 0012, its default mode changed by 0013
- Date: 2026-12-08

## Context

The operator's goal: Enter on a bean starts a real agent team through the
team lead (`rex-team.sh`, being rewritten in Rust by the coding-policy
session), the card follows its status, and Enter again jumps to it. The team
lead's CLI prints one JSON object per command and a
`{"error":{"code","message"}}` envelope on failure. `up` creates a
`team-<task>` Rex session for a git repository, and `spawn` seats an agent in
its own tab with a worktree under `~/.worktrees/` and waits up to 90 s for it.
The coding-policy session confirmed that commands, flags and JSON keep the
Python shape. It said to keep the ids `up` and `spawn` return rather than
labels, since agents may rename their sessions. `status` will report each
worker's block later.

## Decision

- `trellis --team` puts Enter in team mode; the default stays the fake agent tab.
- The lead is a `TeamLead` trait over the CLI (`src/team.rs`). The binary is
  `TRELLIS_TEAM_BIN`, defaulting to
  `~/projects/coding-policy/skills/rex-teamlead/rex-team.sh`. Its state home
  is `TRELLIS_TEAM_HOME`, defaulting to `~/.local/state/trellis/rex-team`, so
  trellis's rounds never mix with a lead's own.
- Task ids are `tr-<bean id>`, refused when they do not fit
  `[a-z][a-z0-9-]{0,30}`. trellis only lists, reads and downs `tr-` tasks.
- A start runs `up`, `spawn --role dev --agent $TRELLIS_TEAM_AGENT`, writes
  the brief (the bean plus the lead's developer rules) and runs `assign`. It
  runs on a background thread. An `up` that worked with a later failure is a
  partial team: it needs the user, never "nothing is running".
- Guards: teams start only in a project with a `.trellis-throwaway` file and
  its own `.git`, only one team runs at a time, and nothing starts while a
  start is in flight. The lead runs with the API-key variables removed, and
  the lead's `spawn` removes them for the agent as well.
- Workers are found by ids: the block from `status` once it reports one,
  then the block `spawn` returned in this run, then the worker label as a last
  resort. Status comes from `program_status` in the team's session and from
  `rex events --all`. View changes count only in trellis's and the teams'
  sessions.
- A jump focuses the worker in its session. It then asks the app to
  `session.select` that session: the owner of trellis's pane if it can,
  otherwise every client on trellis's session that can.
- `X` twice closes: `down` for a team (its writer worktree stays), close for a tab.
- `scripts/fake-rex-team.sh` speaks the same contract with the fake agent, so
  the whole flow runs in Rex without a real agent (`scripts/demo-team.sh`).

## Consequences

- Easier: the team lead stays the one owner of teams, worktrees and briefs;
  trellis is a front end that can be pointed at the Rust lead with one variable.
- Harder: `spawn` can take minutes, so the UI must show a starting state. A
  jump moves the app's view, which a test cannot observe.
- Later work must honour: only `tr-` tasks, only throwaway projects until the
  operator lifts the guard, and ids before labels.

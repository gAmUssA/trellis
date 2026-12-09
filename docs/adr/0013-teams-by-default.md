# 0013 — Teams by default; the stand-in agent behind --demo

- Status: accepted
- Date: 2026-12-08

## Context

Enter ran the stand-in fake agent unless trellis was started with `--team`,
a split that dates from before real dispatch was proven (ADR 0003, ADR 0007).
Since 0.1.0 teams run in any git project with prompts on (ADR 0012). The
operator opened trellis on its own repository with the default key, pressed
Enter, and got the fake agent; a new user would hit the same surprise.
Options considered: keep `--team` opt-in, choose the mode by whether a lead
is installed, or make teams the default with an explicit flag for the stand-in.

## Decision

- Enter starts a team by default. `--demo` swaps in the stand-in agent;
  `--team` is still accepted and changes nothing; both together are refused.
- The mode does not depend on whether a lead is found: without one, Enter
  says the lead is missing and how to set `TRELLIS_TEAM_BIN`, so the cause is
  visible instead of a silent switch to the stand-in.
- With no lead installed, usage is read from `openusage` as plain
  `openusage`, not reported as a failed lead board.
- Rex actions: `trellis_board` opens team mode, `trellis_demo` the stand-in,
  and `trellis_team` stays as an alias of `trellis_board` for old bindings.

## Consequences

- One mode for real use; the stand-in is a deliberate choice for trying
  trellis or for demos (`scripts/demo-live.sh` passes `--demo`).
- Users without the coding-policy lead see a refusal on Enter until they
  install it or pass `--demo`.
- Supersedes ADR 0007's "the default stays the fake agent tab"; the rest of
  0007 stands.

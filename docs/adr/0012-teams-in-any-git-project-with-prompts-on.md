# 0012 — Teams in any git project, with approval prompts on

- Status: accepted
- Date: 2026-12-08

## Context

ADR 0007 let teams start only in projects carrying a `.trellis-throwaway`
file, while real dispatch was unproven. That made a public install useless
for real work: Enter in a real project ran the demo agent or refused. The
lead starts each worker allow-all unless `spawn` gets `--safe`, and an
allow-all worker runs as the operator with no prompt before an edit or a
command. Options considered: keep the marker, an opt-in marker per project,
a confirmation key on top of Enter, or opening teams to any git project with
prompts on by default.

## Decision

- A team may start in any project inside a git repository, including a
  subdirectory of one or a linked worktree (`git rev-parse
  --is-inside-work-tree`). A folder outside git is refused with `git init` as
  the next step. This narrows ADR 0007's guard; one team at a time, `tr-`
  tasks only and the stripped API keys stay.
- trellis passes `--safe` to every `spawn` unless `TRELLIS_TEAM_SAFE=0`. Only
  that explicit operator setting turns prompts off, never a file in the
  project. A worker's question shows on its card as NEEDS YOU.
- The `.trellis-throwaway` marker stays only for fixtures, so the proof
  scripts delete only folders they made.
- No extra confirmation step: Enter on a bean is already the explicit start.

## Consequences

- An installed trellis can run real teams on the operator's projects.
- `--safe` only leaves out the lead's allow-all flag. An agent whose own
  config defaults to bypassing prompts (Claude's `permissions.defaultMode:
  bypassPermissions`) still runs without them, so the default holds only
  once the lead states the ask-first mode itself. trellis documents this
  until the lead does.
- Unattended proofs now set `TRELLIS_TEAM_SAFE=0`, or answer prompts with
  `PROOF_ANSWER=1`.

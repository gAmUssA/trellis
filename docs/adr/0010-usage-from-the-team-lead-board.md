# 0010 — Usage from the team lead's board

- Status: accepted
- Date: 2026-12-08

## Context

ADR 0008 has trellis read `openusage` itself; this record narrows it to the
fallback and to runs without `--team`. coding-policy 2.5.0 gives the
Rex team lead its own usage reading: `rex-team.sh board` returns a top-level
`usage` object keyed by agent kind (`agy`, `claude`, `codex`, `copilot`,
`grok`, `pi`), each `{state, used_percent, window, resets_at, reason}`, with
`state` `known`, `unknown` or `not_applicable` and a fixed `reason` when
unknown. The lead judges staleness and expiry itself, and uses the same
reading when it picks agents. Options: keep reading `openusage` directly, read
only the lead, or read the lead and fall back to `openusage`.

## Decision

- With `--team`, trellis reads usage from the lead's `board` once a minute,
  with `REX_TEAM_HOME` set to trellis's own home and
  `REX_TEAM_OPENUSAGE_BIN` set from `TRELLIS_OPENUSAGE_BIN` when that is set.
- The strip shows one entry per agent kind, under the lead's kind names.
  `pi` is left out: it runs on a local model and has no usage.
- A kind the board's `usage` omits is unknown (`?`, reason `missing`). A
  `known` kind without a figure is unknown. An unknown
  kind shows the lead's reason on wide screens, such as `agy ? stale`.
- If `board` fails, its JSON cannot be read, its `schema_version` is not 1,
  or it has no `usage` object (a lead before 2.5.0, the fake lead), trellis
  reads `openusage` directly under ADR 0008's rules.
- Each change of source is logged in EVENTS: `usage: from the team board`, or
  `usage: team board failed (<code>), read openusage`.
- Without `--team`, trellis reads `openusage` directly, as before.

## Consequences

- Easier: the board shows the same figures the lead uses to choose agents,
  under the names the operator dispatches by.
- Harder: in team mode a reading costs one `board` call, which also reads the
  task records in trellis's team home.
- Later work must honour: unknown is never free, whichever source is used.
  The fallback keeps ADR 0008 in force for the direct path.

# 0008 — Usage strip from openusage

- Status: accepted
- Date: 2026-12-08

## Context

The operator wants each agent subscription's usage on the board. `openusage`
prints the limits its app last fetched as `openusage.limits.v2` JSON and never
refreshes or signs in. Each provider account carries `stale`, `expiresAt`, a
plan, and resources with a kind, a unit, a utilization and a window. The brief
says missing or stale data is unknown, never free capacity.

## Decision

- trellis runs `openusage` (or `TRELLIS_OPENUSAGE_BIN`) once a minute and
  parses it in `src/usage.rs`. Display names are dropped, because they carry
  account emails.
- Each account shows its most used percent limit (consumption, unit percent),
  with the window: `wk`, `mo`, `5h`, `day`. Dollar limits are not shown.
- A figure is unknown (`?`) when the account is `stale`, when `expiresAt` has
  passed at render time, when it has no percent limit, when `openusage` is
  missing, or when it exits 4 (nothing fetched).
- Account ids map to short names: `cursor` is Grok Build, `antigravity` is
  Gemini.

## Consequences

- Easier: one line tells which subscription has room before starting a team.
- Harder: the figure is only as fresh as the openusage app's last fetch.
- Later work must honour: never show unknown as zero, and never record or
  print account display names.

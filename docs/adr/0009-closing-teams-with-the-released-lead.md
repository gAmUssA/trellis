# 0009 — Closing teams with the released team lead

- Status: accepted
- Date: 2026-12-08
- Amends the close step of ADR 0007.

## Context

The first real runs against the released Rust team lead (coding-policy 2.4.0)
showed three behaviours the fake had not modelled:

- `down` after an assignment answers `retro_required` until a retrospective
  is saved with `retro --task T --note FILE`.
- `down` closes the worker tabs but leaves the team's Rex session open.
- Claude's "trust this folder" dialog in a fresh worktree defaults to
  "No, exit". `spawn` answers `not_ready` while that dialog waits.

## Decision

- `X X` runs `down`. On `retro_required` trellis shows that the lead wants a
  retrospective and writes nothing. A second `X X` saves a factual closing
  note as the retro (task, bean, title, the worker's last state, "closed from
  trellis") and then runs `down`. The operator's intent stays explicit, and
  no lessons are invented.
- After a successful `down`, trellis closes the team's Rex session. It only
  does this for its own `tr-` tasks.
- trellis never answers a worker's dialog itself. The card shows needs-you
  until the operator answers in the worker's tab, then Enter resumes.
  `scripts/prove-real-team.sh` answers only Claude's trust question (Down,
  then Enter), and only on a throwaway fixture.
- A brief whose delivery is `delivery_unconfirmed` is never sent again.

## Consequences

- A closed team leaves no session behind. Its writer worktree stays, as the
  lead intends.
- Later work must honour: the retro note only ever records facts trellis
  knows. If the lead's rule changes, the fake lead (`scripts/fake-rex-team.sh`)
  changes with it.

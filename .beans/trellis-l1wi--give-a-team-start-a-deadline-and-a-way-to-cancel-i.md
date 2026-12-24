---
# trellis-l1wi
title: Give a team start a deadline and a way to cancel it
status: completed
type: feature
priority: normal
created_at: 2026-12-09T00:52:06Z
updated_at: 2026-12-24T05:00:44Z
---

A team start runs on a thread with no overall deadline, and X X cannot cancel one in flight. A real run once sat 3.5 minutes after the trust dialog.

## Summary of Changes

- One 5-minute limit covers a whole start; each lead call used to get 5 minutes of its own. `up` has 60 s.
- `X X` on a starting card stops the lead (its whole process group) and then closes what `up` opened, with the usual down and session close. `up` is never cancelled, so the session to close is always known.
- A start that wins the race against the cancel is closed all the same.
- A brief cut off by the limit counts as `delivery_unconfirmed`, so it is never sent twice (ADR 0009).

Live on 2026-12-24 with the coding-policy 4.2.0 lead and Claude: cancelled 5 s into `spawn`, closed within 1 s, no session or process left; the worktree stayed, as after any close, and starting again briefed the worker.

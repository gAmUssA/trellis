---
# trellis-m1oy
title: The lead's --safe leaves Claude in bypass mode when the user's config defaults to it
status: completed
type: bug
priority: high
created_at: 2026-12-09T00:52:06Z
updated_at: 2026-12-24T04:02:25Z
---

The lead's spawn --safe only leaves out the allow-all flag (launch: ["claude"]). Claude then falls back to the user's own permissions.defaultMode; with bypassPermissions the worker runs with no prompts, so trellis's safe default (ADR 0012) does not hold.

The fix belongs in the lead (coding-policy rex-teamlead): state the ask-first mode, such as --permission-mode default for claude. Reported 2026-12-08; tracked upstream as gAmUssA/coding-policy#203, queued after the current Rust round, version not assigned yet. Until then --safe does not guarantee prompts.

- [x] lead release that states the ask-first mode (coding-policy 2.9.0, PR #207)
- [x] trellis proof shows a real prompt reaching NEEDS YOU and being answered

## Summary of Changes

Proved on 2026-12-23 with `scripts/prove-real-team.sh`, TRELLIS_TEAM_SAFE unset, the coding-policy 4.2.0 lead, Claude Code 2.1.357, and `permissions.defaultMode: bypassPermissions` in the user's settings. The worker stopped on a Bash permission prompt, trellis showed the card as NEEDS YOU, three prompts were answered, and the worker finished (`final_state: done`). The README now names the lead versions that keep prompts, in place of the warning that they may not appear.

---
# trellis-m1oy
title: The lead's --safe leaves Claude in bypass mode when the user's config defaults to it
status: todo
type: bug
priority: high
created_at: 2026-12-09T00:52:06Z
updated_at: 2026-12-09T00:52:26Z
parent: trellis-a4ck
---

The lead's spawn --safe only leaves out the allow-all flag (launch: ["claude"]). Claude then falls back to the user's own permissions.defaultMode; with bypassPermissions the worker runs with no prompts, so trellis's safe default (ADR 0012) does not hold.

The fix belongs in the lead (coding-policy rex-teamlead): state the ask-first mode, such as --permission-mode default for claude. Reported 2026-12-08; tracked upstream as gAmUssA/coding-policy#203, queued after the current Rust round, version not assigned yet. Until then --safe does not guarantee prompts.

- [ ] lead release that states the ask-first mode
- [ ] trellis proof shows a real prompt reaching NEEDS YOU and being answered

---
# trellis-sa2l
title: Add the HOMEBREW_TAP_TOKEN secret
status: todo
type: task
priority: high
created_at: 2026-12-09T01:26:41Z
updated_at: 2026-12-09T01:26:41Z
---

So each release writes the formula itself (release.yml bump-tap). The operator creates a fine-grained token with Contents read and write on gAmUssA/homebrew-trellis only, then: gh secret set HOMEBREW_TAP_TOKEN -R gAmUssA/trellis. Without it the job warns and the formula stays on the previous release.

- [ ] token created and stored as the secret
- [ ] next release's bump-tap job pushes the formula

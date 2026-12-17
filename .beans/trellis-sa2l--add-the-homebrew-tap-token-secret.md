---
# trellis-sa2l
title: Add the tap deploy key secret
status: completed
type: task
priority: high
created_at: 2026-12-09T01:26:41Z
updated_at: 2026-12-17T06:04:47Z
---

So each release writes the formula itself (release.yml bump-tap). A fine-grained token cannot be created from the CLI, so the job pushes with a write deploy key instead (ADR 0015): gh repo deploy-key add --allow-write -R gAmUssA/homebrew-trellis, then gh secret set HOMEBREW_TAP_DEPLOY_KEY -R gAmUssA/trellis. Without it the job warns and the formula stays on the previous release.

- [x] deploy key 172797789 (read-write) on the tap, private half stored as HOMEBREW_TAP_DEPLOY_KEY; a dry-run push with it was accepted
- [x] next release's bump-tap job pushes the formula

## Summary of Changes

The v0.3.0 release verified automatic publication. The bump-tap job in run 49988502395 pushed formula commit 354c215. The macOS and Linux install tests passed in tap run 49988706757.

---
# trellis-gigg
title: Print the Rex init.lua lines for the installed trellis
status: completed
type: feature
priority: low
created_at: 2026-12-09T00:52:06Z
updated_at: 2026-12-24T06:31:00Z
---

A trellis rex-snippet command that prints the package.path and setup lines for wherever trellis is installed (brew prefix or source checkout). trellis still never edits init.lua.

## Summary

- `trellis rex-snippet` (first word only; `./rex-snippet` is still a directory) prints the lines on stdout, with the key binding commented out.
- Homebrew: prints the prefix's bin and share links, or opt when unlinked, never the versioned Cellar path. Release folder: its own share. Checkout: rex/ in the source tree.
- No trellis.lua found, or a path package.path cannot express: exit 1 with a message.
- Checked by loading the output in lua (checkout and a fake Homebrew prefix) and with `rex config check`. Not run from a real Homebrew install; the formula's own test now covers that at the next release.

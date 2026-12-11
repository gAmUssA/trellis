# 0011 — Releases and a Homebrew tap

- Status: accepted; its tap credential superseded by 0015
- Date: 2026-12-08

## Context

trellis was built and run from its source checkout: the fake agent was found
through the build's source path, and the team lead at one checkout path. To
hand it to other Rex users it needs installable binaries and paths that hold
outside the checkout. Options considered: crates.io only (needs a Rust
toolchain, and cannot ship the Lua file or the fake agent beside the binary),
cargo-dist (a generator whose workflow and formula are harder to read than the
few steps they replace), or a small release workflow plus a formula in a tap,
the way WorkSync ships.

## Decision

- A `vX.Y.Z` tag matching `Cargo.toml` builds four targets (macOS arm64 and
  x86_64, Linux arm64 and x86_64 on Ubuntu 22.04 for an old glibc).
  `scripts/package.sh` packs each as `trellis-vX.Y.Z-<target>.tar.gz` with
  `bin/trellis` and `share/trellis/` (the Rex Lua, its example init file and
  the fake agent). The GitHub release carries the archives and one checksums
  file.
- `scripts/formula.sh` writes the formula from that checksums file into
  `gAmUssA/homebrew-trellis`, a tap of its own as WorkSync has. The push needs
  a `HOMEBREW_TAP_TOKEN` secret; without it the job warns and the release
  stands. The tap's own CI installs and tests the formula on every change.
- beans is a cask, which a formula cannot depend on, so the formula names it
  in its caveats. Rex is a desktop app and stays a stated prerequisite.
- An installed trellis finds the fake agent at `../share/trellis/` from its
  binary, falling back to the source tree. With `TRELLIS_TEAM_BIN` unset, the
  team lead is the first of a `~/projects/coding-policy` checkout and the
  coding-policy tessl install.
- CI runs fmt, clippy, shellcheck and the tests on Ubuntu and macOS with beans
  pinned. The one test that needs Rex is ignored there and run by hand.

## Consequences

- `brew install gamussa/trellis/trellis` installs a binary with no Rust
  toolchain; the Lua for Rex sits at `$(brew --prefix)/share/trellis`.
- Releasing is a version bump and a tag. The tap token is a manual secret to
  create and renew.
- Later work must keep the archive layout, since the formula and the fake
  agent lookup depend on it, and must keep `scripts/formula.sh` and the
  release targets in step.

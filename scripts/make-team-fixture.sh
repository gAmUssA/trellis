#!/usr/bin/env bash
# Create a throwaway beans project for team dispatch: a copy of
# tests/fixtures/sample outside this repo, its own git repository, and the
# .trellis-throwaway marker, which the proof scripts check before deleting it.
# Usage: scripts/make-team-fixture.sh [DIR]   (default: $TMPDIR/trellis-fixture-<time>)
# Prints {"path": DIR}. Refuses a DIR that exists, so a run never reuses one.
set -euo pipefail

main() {
  local root dir
  root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
  dir="${1:-${TMPDIR:-/tmp}/trellis-fixture-$(date +%Y%m%d-%H%M%S)}"
  if [[ -e "$dir" ]]; then
    echo "$dir already exists; pass a new path so a throwaway is never reused." >&2
    exit 1
  fi
  mkdir -p "$dir"
  cp -R "$root/tests/fixtures/sample/.beans" "$root/tests/fixtures/sample/.beans.yml" "$dir/"
  touch "$dir/.trellis-throwaway"
  # A harmless task for a real agent: one line in one file.
  cat >"$dir/.beans/demo-prov--greeting.md" <<'BEAN'
---
# demo-prov
title: "Add a greeting line to NOTES.md"
status: todo
type: task
priority: high
created_at: 2026-12-08T07:00:00Z
updated_at: 2026-12-08T07:00:00Z
---

Create NOTES.md at the repository root containing exactly one line:

    hello from the team

Commit it on your branch. Change nothing else. This is a throwaway project used to prove team dispatch.
BEAN
  printf '# trellis throwaway fixture\n\nA disposable beans project for team dispatch tests. Delete it when done.\n' >"$dir/README.md"
  git -C "$dir" init -q
  git -C "$dir" add -A
  git -C "$dir" -c user.name=trellis -c user.email=trellis@localhost commit -q -m "Seed the throwaway fixture"
  printf '{"path":"%s"}\n' "$dir"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  main "$@"
fi

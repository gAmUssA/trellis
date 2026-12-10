#!/usr/bin/env bash
# Regenerate tests/fixtures/sample and tests/fixtures/empty: fixed beans with
# fixed dates, covering every status, type and priority, parents, blockers,
# a long title, a wide-character title, an unknown priority and Markdown
# bodies with checklists.
# Usage: scripts/make-fixture.sh   (idempotent; rewrites both fixtures)
# Env: TRELLIS_FIXTURE_ROOT writes the fixtures there instead (tests use this).
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
fixtures="${TRELLIS_FIXTURE_ROOT:-$root/tests/fixtures}"
sample="$fixtures/sample"
empty="$fixtures/empty"

config() {
  printf 'beans:\n    path: .beans\n    prefix: demo-\n    id_length: 4\n    default_status: todo\n    default_type: task\n'
}

# mk ID STATUS TYPE PRIORITY CREATED UPDATED SLUG TITLE [EXTRA_FRONT_MATTER] [BODY]
mk() {
  local id=$1 st=$2 ty=$3 pr=$4 cr=$5 up=$6 slug=$7 title=$8 extra=${9:-}
  local body=${10:-Fixture bean for trellis tests.}
  {
    printf -- '---\n# demo-%s\ntitle: "%s"\nstatus: %s\ntype: %s\npriority: %s\n' "$id" "$title" "$st" "$ty" "$pr"
    printf 'created_at: %s\nupdated_at: %s\n' "$cr" "$up"
    if [[ -n "$extra" ]]; then printf '%b\n' "$extra"; fi
    printf -- '---\n\n%b\n' "$body"
  } >"$sample/.beans/demo-$id--$slug.md"
}

main() {
  rm -rf "$sample" "$empty"
  mkdir -p "$sample/.beans" "$empty/.beans"
  config >"$sample/.beans.yml"
  config >"$empty/.beans.yml"
  touch "$empty/.beans/.gitkeep"

  mk m1a0 in-progress milestone high 2026-11-01T09:00:00Z 2026-12-01T09:00:00Z milestone-1 "Milestone 1: read-only board"
  mk e2b0 todo epic normal 2026-11-02T09:00:00Z 2026-11-20T09:00:00Z agent-dispatch "Agent dispatch from a card"
  mk f3c0 in-progress feature normal 2026-11-10T09:00:00Z 2026-12-07T21:00:00Z sections "Sections grouped by what to do next" 'parent: demo-m1a0'
  # shellcheck disable=SC2016 # the backticks are Markdown, not a command
  mk t5e0 todo task high 2026-11-15T09:00:00Z 2026-12-06T12:00:00Z snapshots "Snapshot tests at 40 and 120 columns" 'parent: demo-m1a0' \
    'Snapshot the board so a layout change shows up in review.\n\n## Checklist\n\n- [x] Fixed clock and fixture project\n- [x] 40 and 120 column frames\n- [ ] Detail panel frames\n  - [ ] narrow\n- [ ] Re-record with `TRELLIS_UPDATE_SNAPSHOTS=1`\n\n```sh\ncargo test --test render\n```\n\nSee [the TestBackend docs](https://docs.rs/ratatui) for **details**.'
  mk b4d0 todo bug critical 2026-12-05T09:00:00Z 2026-12-07T23:30:00Z flicker "Board flickers on refresh" 'parent: demo-m1a0' \
    '- [x] Reproduce at 120 columns\n- [x] Draw into one buffer'
  mk t6f0 todo task normal 2026-11-16T09:00:00Z 2026-12-02T12:00:00Z short-ids "Narrow layout drops the project prefix from ids"
  mk t7g0 todo task low 2026-11-17T09:00:00Z 2026-11-18T12:00:00Z long-title "A very long title that keeps going well past any sensible width so that truncation with an ellipsis is exercised"
  mk t8h0 todo task deferred 2026-10-01T09:00:00Z 2026-10-02T12:00:00Z several-projects "Several projects in one pane"
  mk f9i0 todo feature normal 2026-11-20T09:00:00Z 2026-11-21T09:00:00Z enter-dispatches "Enter dispatches agent work" 'parent: demo-e2b0\nblocked_by:\n    - demo-t5e0'
  mk t0j0 todo task normal 2026-11-22T09:00:00Z 2026-11-22T10:00:00Z jump-to-agent "Jump to an agent tab when blocked" 'parent: demo-e2b0\nblocked_by:\n    - demo-x1k0'
  mk d1l0 draft feature normal 2026-12-03T09:00:00Z 2026-12-07T08:00:00Z usage-strip "Usage strip from openusage"
  mk u2m0 todo task normal 2026-11-25T09:00:00Z 2026-11-26T09:00:00Z wide-title "日本語のタイトルで幅を確認する"
  mk w3n0 todo task someday 2026-11-27T09:00:00Z 2026-11-28T09:00:00Z odd-priority "Odd priority is kept"
  mk c4o0 completed task normal 2026-10-10T09:00:00Z 2026-10-20T09:00:00Z pick-stack "Pick the stack" 'parent: demo-m1a0'
  mk c5p0 completed feature high 2026-10-11T09:00:00Z 2026-11-30T09:00:00Z read-cli "Read beans through the CLI" 'parent: demo-m1a0'
  mk c6q0 completed bug normal 2026-10-12T09:00:00Z 2026-11-05T09:00:00Z colour-codes "Colour codes leak into piped JSON"
  mk x1k0 scrapped task normal 2026-10-13T09:00:00Z 2026-10-14T09:00:00Z parse-files "Parse bean files directly"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  main "$@"
fi

#!/usr/bin/env bash
# Prove team dispatch end to end in Rex: a throwaway fixture, `trellis --team`
# in a split, Enter on demo-f3c0 starts a team through TRELLIS_TEAM_BIN (the
# fake team lead by default), the card follows the worker's status, Enter
# again focuses the team's worker, X X closes the team. Each step is
# captured under docs/captures/team-*-<cols>.{html,txt}. trellis runs in a
# demo session of its own that no app shows, so the pane keeps its size and
# no app is moved; the app switch of a jump is therefore reported, not required.
# Usage: scripts/demo-team.sh COLUMNS ROWS   (inside a Rex pane)
# Env: TRELLIS_TEAM_BIN (default scripts/fake-rex-team.sh); DEMO_WAIT seconds
#      for the worker to start (default 20; a real agent needs ~120).
# Closes only what it created, puts the app back on this session, and exits
# 0 when every step showed the expected state, 1 otherwise, 2 on usage.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
out="$root/docs/captures"
TRELLIS_BLOCK=""
DEMO_SESSION=""
FIXTURE=""
TEAM_HOME=""
readonly TASK="tr-demo-f3c0"

rexc() { rex --autostart=false --timeout 5s "$@"; }
wait_s() { perl -e 'select(undef,undef,undef,$ARGV[0])' "$1"; }

team_session() {
  [[ -n "$TEAM_HOME" && -f "$TEAM_HOME/$TASK.json" ]] || return 0
  python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("session") or "")' "$TEAM_HOME/$TASK.json"
}

cleanup() {
  local s
  s=$(team_session)
  if [[ -n "$s" ]] && ! REX_TEAM_HOME="$TEAM_HOME" "$TEAM_BIN" down --task "$TASK" >/dev/null 2>&1; then
    echo "warning: team $TASK may still be up in $s; close it with: REX_TEAM_HOME=$TEAM_HOME $TEAM_BIN down --task $TASK" >&2
  fi
  if [[ -n "$DEMO_SESSION" ]] && ! rexc api call -s "$DEMO_SESSION" session.destroy "{\"session_id\":\"$DEMO_SESSION\"}" >/dev/null 2>&1; then
    echo "warning: could not close the demo session $DEMO_SESSION" >&2
  fi
  if ! rexc api call -s "$REX_BLOCK" session.focus_block "{\"block_id\":\"$REX_BLOCK\"}" >/dev/null 2>&1; then
    echo "warning: could not refocus $REX_BLOCK" >&2
  fi
  if [[ -n "$FIXTURE" && -d "$FIXTURE" ]]; then rm -rf "$FIXTURE"; fi
  if [[ -n "$TEAM_HOME" && -d "$TEAM_HOME" ]]; then rm -rf "$TEAM_HOME"; fi
  return 0
}

capture() {
  rexc -s "$DEMO_SESSION" capture -b "$TRELLIS_BLOCK" --format=html >"$out/$1.html"
  rexc -s "$DEMO_SESSION" capture -b "$TRELLIS_BLOCK" >"$out/$1.txt"
}

expect() {
  if ! grep -q -- "$2" "$out/$1.txt"; then
    echo "step $1: expected to see '$2'; see $out/$1.txt" >&2
    exit 1
  fi
}

# wait_for STEP TEXT SECONDS: capture until TEXT shows or time runs out.
wait_for() {
  local i
  for ((i = 0; i < $3; i++)); do
    capture "$1"
    if grep -q -- "$2" "$out/$1.txt"; then return 0; fi
    wait_s 1
  done
  expect "$1" "$2"
}

main() {
  [[ $# -eq 2 ]] || { echo "usage: scripts/demo-team.sh COLUMNS ROWS" >&2; exit 2; }
  [[ -n "${REX_BLOCK:-}" ]] || { echo "Run inside a Rex pane (REX_BLOCK is unset)." >&2; exit 1; }
  local cols=$1 rows=$2 tag=$1
  TEAM_BIN="${TRELLIS_TEAM_BIN:-$root/scripts/fake-rex-team.sh}"
  cargo build --release -q --manifest-path "$root/Cargo.toml"
  mkdir -p "$out"
  trap cleanup EXIT

  FIXTURE=$("$root/scripts/make-team-fixture.sh" | python3 -c 'import json,sys; print(json.load(sys.stdin)["path"])')
  TEAM_HOME=$(mktemp -d "${TMPDIR:-/tmp}/trellis-team-home.XXXXXX")

  local created
  created=$(rexc session new "trellis-demo-$$" --json --cwd "$FIXTURE" \
    --env "TRELLIS_TEAM_BIN=$TEAM_BIN" --env "TRELLIS_TEAM_HOME=$TEAM_HOME" -- \
    "$root/target/release/trellis" --team "$FIXTURE")
  DEMO_SESSION=$(printf '%s' "$created" | python3 -c 'import json,sys; print(json.load(sys.stdin)["session_id"])')
  TRELLIS_BLOCK=$(printf '%s' "$created" | python3 -c 'import json,sys; print(json.load(sys.stdin)["initial_windows"][0]["block_ids"][0])')
  rexc -s "$DEMO_SESSION" block call -b "$TRELLIS_BLOCK" resize "{\"columns\":$cols,\"rows\":$rows}" >/dev/null
  wait_s 2
  local size
  size=$(rexc -s "$DEMO_SESSION" block call -b "$TRELLIS_BLOCK" size | python3 -c 'import json,sys; d=json.load(sys.stdin); print("%sx%s" % (d["columns"], d["rows"]))')
  [[ "$size" == "${cols}x${rows}" ]] || { echo "the trellis pane is $size, wanted ${cols}x${rows}" >&2; exit 1; }

  rexc -s "$DEMO_SESSION" send -b "$TRELLIS_BLOCK" j
  wait_s 0.3
  rexc -s "$DEMO_SESSION" send -b "$TRELLIS_BLOCK" $'\r'
  wait_s 0.8
  capture "team-starting-$tag"
  expect "team-starting-$tag" "Starting a team for f3c0"

  wait_for "team-working-$tag" "Team started for f3c0" "${DEMO_WAIT:-20}"
  local session
  session=$(team_session)
  [[ -n "$session" ]] || { echo "no team session recorded for $TASK" >&2; exit 1; }

  wait_s 4
  wait_for "team-needs-you-$tag" "NEEDS YOU" 20

  rexc -s "$DEMO_SESSION" send -b "$TRELLIS_BLOCK" $'\r'
  wait_s 1.5
  capture "team-jumped-$tag"
  local switched=false
  if grep -q -- "Jumped to f3c0" "$out/team-jumped-$tag.txt"; then
    switched=true
  else
    expect "team-jumped-$tag" "could not switch the app"
  fi
  local focused worker
  worker=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["block"])' "$TEAM_HOME/$TASK.json")
  focused=$(rexc api call -s "$session" session.view | python3 -c 'import json,sys; d=json.load(sys.stdin); w=[w for w in d["windows"] if w["window_id"]==d["active_window_id"]][0]; print(w["focused_block_id"])')
  [[ "$focused" == "$worker" ]] || { echo "Enter did not focus the team worker ($focused != $worker)" >&2; exit 1; }

  rexc -s "$DEMO_SESSION" send -b "$TRELLIS_BLOCK" X
  wait_s 0.3
  capture "team-close-armed-$tag"
  expect "team-close-armed-$tag" "X again closes f3c0's team"
  rexc -s "$DEMO_SESSION" send -b "$TRELLIS_BLOCK" X
  wait_s 2
  # The lead refuses down until a retrospective is saved; X X again saves one.
  capture "team-retro-$tag"
  expect "team-retro-$tag" "wants a retrospective"
  rexc -s "$DEMO_SESSION" send -b "$TRELLIS_BLOCK" X
  wait_s 0.3
  rexc -s "$DEMO_SESSION" send -b "$TRELLIS_BLOCK" X
  wait_s 2
  capture "team-closed-$tag"
  expect "team-closed-$tag" "Closed f3c0's agent"
  if rexc session list --json | python3 -c 'import json,sys; sys.exit(0 if any(s["session_id"]==sys.argv[1] for s in json.load(sys.stdin)["sessions"]) else 1)' "$session"; then
    echo "X X left the team session $session up" >&2
    exit 1
  fi
  echo "{\"ok\":true,\"size\":\"${cols}x${rows}\",\"team_bin\":\"$TEAM_BIN\",\"app_switched\":$switched,\"captures\":\"docs/captures/team-*-$tag.*\"}"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  main "$@"
fi

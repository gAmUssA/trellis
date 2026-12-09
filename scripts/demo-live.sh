#!/usr/bin/env bash
# Prove live agent status end to end in Rex, with the fake agent only:
# start trellis on the fixture in a session of its own (no app resizes it), press Enter on demo-f3c0, wait for
# the agent to block, reload with r and open a second trellis (status must
# survive a fresh read), jump with n, answer it, and capture each step under
# docs/captures/slice3-*.{html,txt}. Closes only the blocks it opened, and
# refuses to start if a demo-f3c0 agent tab already exists.
# Usage: scripts/demo-live.sh COLUMNS ROWS   (run inside a Rex pane; builds release first)
# Exit 0 when every step showed the expected state, 1 otherwise, 2 on usage.
set -euo pipefail

TRELLIS_BLOCK=""
SECOND_BLOCK=""
DEMO_SESSION=""
readonly AGENT_LABEL="trellis:demo-f3c0"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
out="$root/docs/captures"

rexc() { rex --autostart=false --timeout 5s "$@"; }
wait_s() { perl -e 'select(undef,undef,undef,$ARGV[0])' "$1"; }

cleanup() {
  if [[ -n "$DEMO_SESSION" ]] && ! rexc api call -s "$DEMO_SESSION" session.destroy "{\"session_id\":\"$DEMO_SESSION\"}" >/dev/null 2>&1; then
    echo "warning: could not close the demo session $DEMO_SESSION" >&2
  fi
  return 0
}

# The demo's own agent tab only (label trellis:demo-f3c0).
agent_blocks() {
  [[ -n "$DEMO_SESSION" ]] || return 0
  rexc api call -s "$DEMO_SESSION" session.list_blocks |
    python3 -c 'import json,sys; print(" ".join(b["block_id"] for b in json.load(sys.stdin)["blocks"] if b.get("label")==sys.argv[1]))' "$AGENT_LABEL"
}

# start_trellis COLUMNS ROWS LABEL: print the new block id. The first call
# creates the demo session; later ones open a window in it.
start_trellis() {
  local block
  if [[ -z "$DEMO_SESSION" ]]; then
    echo "start_trellis needs the demo session" >&2
    exit 1
  fi
  block=$(rexc -s "$DEMO_SESSION" run --json --focus=false --label "$3" -- \
    "$root/target/release/trellis" --demo "$root/tests/fixtures/sample" |
    python3 -c 'import json,sys; print(json.load(sys.stdin)["block_ids"][0])')
  rexc -s "$DEMO_SESSION" block call -b "$block" resize "{\"columns\":$1,\"rows\":$2}" >/dev/null
  echo "$block"
}

capture() {
  rexc -s "$DEMO_SESSION" capture -b "$1" --format=html >"$out/$2.html"
  rexc -s "$DEMO_SESSION" capture -b "$1" >"$out/$2.txt"
}

expect() {
  if ! grep -q -- "$2" "$out/$1.txt"; then
    echo "step $1: expected to see '$2'; see $out/$1.txt" >&2
    exit 1
  fi
}

main() {
  [[ $# -eq 2 ]] || { echo "usage: scripts/demo-live.sh COLUMNS ROWS" >&2; exit 2; }
  [[ -n "${REX_BLOCK:-}" ]] || { echo "Run inside a Rex pane (REX_BLOCK is unset)." >&2; exit 1; }
  local cols=$1 rows=$2 tag="${1}"
  if [[ -n "$(agent_blocks)" ]]; then
    echo "A $AGENT_LABEL tab is already open; close it first (the demo only closes what it opened)." >&2
    exit 1
  fi
  cargo build --release -q --manifest-path "$root/Cargo.toml"
  mkdir -p "$out"
  trap cleanup EXIT

  local created
  created=$(rexc session new "trellis-live-demo-$$" --json -- "$root/target/release/trellis" --demo "$root/tests/fixtures/sample")
  DEMO_SESSION=$(printf '%s' "$created" | python3 -c 'import json,sys; print(json.load(sys.stdin)["session_id"])')
  TRELLIS_BLOCK=$(printf '%s' "$created" | python3 -c 'import json,sys; print(json.load(sys.stdin)["initial_windows"][0]["block_ids"][0])')
  rexc -s "$DEMO_SESSION" block call -b "$TRELLIS_BLOCK" resize "{\"columns\":$cols,\"rows\":$rows}" >/dev/null
  wait_s 1.5

  rexc -s "$DEMO_SESSION" send -b "$TRELLIS_BLOCK" j
  wait_s 0.3
  rexc -s "$DEMO_SESSION" send -b "$TRELLIS_BLOCK" $'\r'
  wait_s 2
  capture "$TRELLIS_BLOCK" "slice3-working-$tag"
  expect "slice3-working-$tag" "Agent started for f3c0"

  wait_s 4
  capture "$TRELLIS_BLOCK" "slice3-needs-you-$tag"
  expect "slice3-needs-you-$tag" "NEEDS YOU"

  # A fresh read (r, and a second trellis) must agree with the stream.
  rexc -s "$DEMO_SESSION" send -b "$TRELLIS_BLOCK" r
  wait_s 1.5
  capture "$TRELLIS_BLOCK" "slice3-reloaded-$tag"
  expect "slice3-reloaded-$tag" "NEEDS YOU"
  SECOND_BLOCK=$(start_trellis "$cols" "$rows" trellis-demo-2)
  wait_s 2
  capture "$SECOND_BLOCK" "slice3-second-$tag"
  expect "slice3-second-$tag" "⚑"
  rexc -s "$DEMO_SESSION" block close "$SECOND_BLOCK" >/dev/null
  SECOND_BLOCK=""

  rexc -s "$DEMO_SESSION" send -b "$TRELLIS_BLOCK" n
  wait_s 1
  local agent
  agent=$(agent_blocks)
  local active
  active=$(rexc api call -s "$DEMO_SESSION" session.view |
    python3 -c 'import json,sys; d=json.load(sys.stdin); w=[w for w in d["windows"] if w["window_id"]==d["active_window_id"]][0]; print(w["focused_block_id"])')
  [[ "$active" == "$agent" ]] || { echo "n did not focus the agent tab ($active != $agent)" >&2; exit 1; }
  capture "$agent" "slice3-agent-$tag"

  rexc -s "$DEMO_SESSION" send -b "$agent" $'\r'
  wait_s 6
  capture "$TRELLIS_BLOCK" "slice3-done-$tag"
  expect "slice3-done-$tag" "✓"

  rexc -s "$DEMO_SESSION" send -b "$agent" $'\r'
  wait_s 2
  capture "$TRELLIS_BLOCK" "slice3-closed-$tag"
  # Wide panes list agents in a side panel (and log "✓ done" in EVENTS);
  # narrow ones only have the card's slot.
  if (( cols >= 110 )); then
    expect "slice3-closed-$tag" "none yet"
  elif grep -q -- "✓" "$out/slice3-closed-$tag.txt"; then
    echo "step closed: the agent slot should be empty once the tab exits" >&2
    exit 1
  fi
  echo "{\"ok\":true,\"size\":\"${cols}x${rows}\",\"captures\":\"docs/captures/slice3-*-$tag.*\"}"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  main "$@"
fi

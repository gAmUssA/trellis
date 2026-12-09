#!/usr/bin/env bash
# Run a command in a temporary Rex session of exactly COLUMNS x ROWS, capture
# the screen as HTML and text under docs/captures/NAME.{html,txt}, then close
# the session. A session of its own keeps any app from resizing the pane.
# Usage: scripts/capture.sh NAME COLUMNS ROWS [--keys KEYS] -- COMMAND...
#   --keys KEYS  text sent to the program before capturing (e.g. "zG")
# Env: CAPTURE_WAIT seconds to let the program draw (default 2).
# Exit 0 on capture, 1 on Rex failure, 2 on usage. Prints a JSON summary.
set -euo pipefail

CAPTURE_SESSION=""

rexc() { rex --autostart=false --timeout 5s "$@"; }

usage() { echo "usage: scripts/capture.sh NAME COLUMNS ROWS [--keys KEYS] -- COMMAND..." >&2; exit 2; }

cleanup() {
  if [[ -n "$CAPTURE_SESSION" ]] && ! rexc api call -s "$CAPTURE_SESSION" session.destroy "{\"session_id\":\"$CAPTURE_SESSION\"}" >/dev/null 2>&1; then
    echo "warning: could not close capture session $CAPTURE_SESSION" >&2
  fi
  return 0
}

main() {
  [[ $# -ge 5 ]] || usage
  local name=$1 cols=$2 rows=$3 keys=""
  shift 3
  if [[ $1 == --keys ]]; then keys=$2; shift 2; fi
  [[ $1 == -- ]] || usage
  shift

  local root out created block size
  root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
  out="$root/docs/captures"
  mkdir -p "$out"
  trap cleanup EXIT

  created=$(rexc session new "capture-$name" --json -- "$@")
  CAPTURE_SESSION=$(printf '%s' "$created" | python3 -c 'import json,sys; print(json.load(sys.stdin)["session_id"])')
  block=$(printf '%s' "$created" | python3 -c 'import json,sys; print(json.load(sys.stdin)["initial_windows"][0]["block_ids"][0])')
  rexc -s "$CAPTURE_SESSION" block call -b "$block" resize "{\"columns\":$cols,\"rows\":$rows}" >/dev/null
  perl -e 'select(undef,undef,undef,$ARGV[0])' "${CAPTURE_WAIT:-2}"
  if [[ -n "$keys" ]]; then
    rexc -s "$CAPTURE_SESSION" send -b "$block" "$keys"
    perl -e 'select(undef,undef,undef,0.8)'
  fi
  size=$(rexc -s "$CAPTURE_SESSION" block call -b "$block" size | python3 -c 'import json,sys; d=json.load(sys.stdin); print("%sx%s" % (d["columns"], d["rows"]))')
  [[ "$size" == "${cols}x${rows}" ]] || { echo "pane is $size, wanted ${cols}x${rows}; capture aborted." >&2; exit 1; }
  rexc -s "$CAPTURE_SESSION" capture -b "$block" --format=html >"$out/$name.html"
  rexc -s "$CAPTURE_SESSION" capture -b "$block" >"$out/$name.txt"
  echo "{\"name\":\"$name\",\"size\":\"$size\",\"html\":\"docs/captures/$name.html\",\"text\":\"docs/captures/$name.txt\"}"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  main "$@"
fi

#!/usr/bin/env bash
# A stand-in for the Rex team lead (rex-team.sh) for demos: the same commands,
# flags, stdout JSON and stderr error envelope trellis uses, with
# scripts/fake-agent.sh as the worker. It never runs a real agent.
# Usage: fake-rex-team.sh up|spawn|assign|status|retro|down --task T [--repo R] [--role R] [--agent A] [--brief F] [--note F] [--safe]
# Like the released lead, down answers retro_required after an assignment until retro saves a note,
# and names the session it leaves open with workers_left.
# It has no board, so trellis reads openusage itself (ADR 0010's fallback).
# Env: REX_TEAM_HOME (required; state lives in $REX_TEAM_HOME/<task>.json);
#      FAKE_TEAM_NOT_READY=1 makes spawn seat the worker but answer not_ready;
#      FAKE_TEAM_LEAK_KEY=1 starts the worker with a dummy ANTHROPIC_API_KEY (to test the key check).
# Exit: 0 success; 1 failure, with {"error":{"code","message"}} on stderr; 2 usage.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
rexc() { rex --autostart=false --timeout 5s "$@"; }

fail() {
  python3 -c 'import json,sys; print(json.dumps({"error":{"code":sys.argv[1],"message":sys.argv[2]}}))' "$1" "$2" >&2
  exit "${3:-1}"
}

# state_get KEY: a value from the task's state file, empty when missing.
state_get() {
  python3 -c 'import json,os,sys; p=sys.argv[1]; d=json.load(open(p)) if os.path.exists(p) else {}; print(d.get(sys.argv[2]) or "")' "$state" "$1"
}

state_put() {
  python3 - "$state" "$@" <<'PY'
import json, os, sys
path, pairs = sys.argv[1], sys.argv[2:]
data = json.load(open(path)) if os.path.exists(path) else {"fake": True}
for pair in pairs:
    key, _, value = pair.partition("=")
    data[key] = value
json.dump(data, open(path, "w"))
PY
}

session_alive() {
  [[ -n "$1" ]] && rexc session list --json | python3 -c 'import json,sys; sys.exit(0 if any(s["session_id"]==sys.argv[1] for s in json.load(sys.stdin)["sessions"]) else 1)' "$1"
}

worker_state() {
  local out
  if ! out=$(rexc -s "$1" block call -b "$2" program_status 2>/dev/null); then echo "unknown"; return 0; fi
  printf '%s' "$out" | python3 -c 'import json,sys; r=json.load(sys.stdin)["records"]; print(r[0]["state"] if r else "unknown")'
}

main() {
  [[ $# -ge 1 ]] || fail usage "missing command" 2
  local cmd=$1 task="" repo="" role="" agent="" brief="" note=""
  shift
  while [[ $# -gt 0 ]]; do
    case $1 in
      --task) task=$2; shift 2 ;;
      --repo) repo=$2; shift 2 ;;
      --role) role=$2; shift 2 ;;
      --agent) agent=$2; shift 2 ;;
      --brief) brief=$2; shift 2 ;;
      --note) note=$2; shift 2 ;;
      --safe) shift ;; # the fake agent always asks before acting
      *) fail usage "unknown argument $1" 2 ;;
    esac
  done
  [[ "$task" =~ ^[a-z][a-z0-9-]{0,30}$ ]] || fail usage "task must match [a-z][a-z0-9-]{0,30}" 2
  [[ -n "${REX_TEAM_HOME:-}" ]] || fail usage "REX_TEAM_HOME is required" 2
  mkdir -p "$REX_TEAM_HOME"
  state="$REX_TEAM_HOME/$task.json"

  case $cmd in
    up)
      git -C "$repo" rev-parse --git-dir >/dev/null 2>&1 || fail not_a_repo "$repo is not a git repository"
      local session
      session=$(state_get session)
      if session_alive "$session"; then
        printf '{"task":"%s","session":"%s","base":"","reused":true,"workers":[]}\n' "$task" "$session"
        return 0
      fi
      session=$(rexc session new "team-$task" --cwd "$repo" --json | python3 -c 'import json,sys; print(json.load(sys.stdin)["session_id"])')
      state_put "session=$session" "repo=$repo" "block="
      printf '{"task":"%s","session":"%s","base":"","reused":false,"workers":[]}\n' "$task" "$session"
      ;;
    spawn)
      local session repo_dir block
      session=$(state_get session)
      repo_dir=$(state_get repo)
      session_alive "$session" || fail no_session "run up --task $task first"
      block=$(state_get block)
      if [[ -n "$block" ]] && rexc -s "$session" block call -b "$block" size >/dev/null 2>&1; then
        # A seated worker is reused, as the real lead does.
        printf '{"task":"%s","role":"%s","block":"%s","worktree":"%s","branch":null,"commit":"","state":"%s","reused":true}\n' \
          "$task" "$role" "$block" "$repo_dir" "$(worker_state "$session" "$block")"
        return 0
      fi
      block=$(rexc -s "$session" run --json --focus=false --label "$task-$role" --cwd "$repo_dir" -- \
        env FAKE_AGENT_WAIT_BRIEF=1 FAKE_AGENT_DIALOG="${FAKE_TEAM_NOT_READY:-0}" ${FAKE_TEAM_LEAK_KEY:+ANTHROPIC_API_KEY=dummy-not-a-key} \
        "$root/scripts/fake-agent.sh" "$task" "fake $agent worker" |
        python3 -c 'import json,sys; print(json.load(sys.stdin)["block_ids"][0])')
      state_put "block=$block" "role=$role" "agent=$agent"
      perl -e 'select(undef,undef,undef,1)'
      if [[ "${FAKE_TEAM_NOT_READY:-0}" == 1 ]]; then
        fail not_ready "$agent in tab $task-$role reported no ready prompt — answer its startup dialog there"
      fi
      printf '{"task":"%s","role":"%s","block":"%s","worktree":"%s","branch":null,"commit":"","state":"%s","reused":false}\n' \
        "$task" "$role" "$block" "$repo_dir" "$(worker_state "$session" "$block")"
      ;;
    assign)
      local session block
      session=$(state_get session)
      block=$(state_get block)
      [[ -n "$block" ]] || fail no_worker "no $role worker on $task"
      [[ -f "$brief" ]] || fail no_brief "brief $brief not found"
      rexc -s "$session" send -b "$block" --submit "$(head -1 "$brief")"
      state_put "assigned=1" "retro="
      printf '{"task":"%s","role":"%s","sent":true}\n' "$task" "$role"
      ;;
    status)
      [[ -f "$state" ]] || fail no_task "no task $task"
      local session block role_name
      session=$(state_get session)
      block=$(state_get block)
      role_name=$(state_get role)
      if [[ -n "$block" ]] && session_alive "$session"; then
        printf '{"task":"%s","session":"%s","workers":{"%s":{"agent":"%s","state":"%s","block":"%s"}}}\n' \
          "$task" "$session" "$role_name" "$(state_get agent)" "$(worker_state "$session" "$block")" "$block"
      else
        printf '{"task":"%s","session":"%s","workers":{}}\n' "$task" "$session"
      fi
      ;;
    retro)
      [[ -f "$state" ]] || fail no_task "no task $task"
      [[ -f "$note" ]] || fail no_note "note $note not found"
      state_put "retro=1"
      printf '{"task":"%s","saved":true}\n' "$task"
      ;;
    down)
      [[ -f "$state" ]] || fail no_task "no task $task"
      if [[ "$(state_get assigned)" == 1 && "$(state_get retro)" != 1 ]]; then
        fail retro_required "no retrospective saved after the latest assignment of dev — write one with \`team retro --task $task --note <file>\`, then run \`team down\` again"
      fi
      local session
      session=$(state_get session)
      block=$(state_get block)
      # Like the real lead: close the worker tab, leave the session open.
      if [[ -n "$block" ]] && session_alive "$session"; then
        if ! rexc -s "$session" block close "$block" >/dev/null 2>&1; then echo "warning: worker $block was already gone" >&2; fi
      fi
      state_put "block="
      printf '{"task":"%s","session":"%s","workers_left":0,"closed":["dev"],"worktrees_removed":[],"worktrees_kept":[]}\n' "$task" "$session"
      ;;
    *) fail usage "unknown command $cmd" 2 ;;
  esac
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  main "$@"
fi

#!/usr/bin/env bash
# Prove team dispatch against a team lead CLI, real or fake, on a fresh
# throwaway fixture: Enter on demo-prov starts one team; a startup dialog
# (not_ready) is answered and the start resumed; the worker's environment is
# checked for API keys by name only; Enter again focuses the worker; the run
# waits for the worker to finish; X X closes the team; then the script removes
# the writer worktree, the fixture and the state home it created.
# Usage: scripts/prove-real-team.sh TEAM_BIN   (inside a Rex pane)
# Env: TRELLIS_TEAM_AGENT (default claude); START_WAIT (default 240 s);
#      DONE_WAIT (default 600 s); PROOF_ANSWER (default 1) answers a worker
#      that blocks with Enter (a permission prompt), at most MAX_ANSWERS
#      (default 12) times, after checking trellis shows it as needs you; 0
#      leaves it blocked. TRELLIS_TEAM_SAFE is passed on to trellis when set.
# Prints one JSON summary; exit 0 when every step held, 1 otherwise, 2 on usage.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
out="$root/docs/captures"
readonly BEAN="demo-prov" TASK="tr-demo-prov" ROLE="dev"
TEAM_BIN=""
FIXTURE=""
TEAM_HOME=""
DEMO_SESSION=""
TRELLIS_BLOCK=""

rexc() { rex --autostart=false --timeout 5s "$@"; }
wait_s() { perl -e 'select(undef,undef,undef,$ARGV[0])' "$1"; }
lead() { REX_TEAM_HOME="$TEAM_HOME" "$TEAM_BIN" "$@"; }

team_session() {
  local st
  if ! st=$(lead status --task "$TASK" 2>/dev/null); then return 0; fi
  printf '%s' "$st" | python3 -c 'import json,sys; print(json.load(sys.stdin).get("session") or "")'
}

worker_block() {
  local s=$1
  rexc -s "$s" api call session.list_blocks | python3 -c 'import json,sys; print(next((b["block_id"] for b in json.load(sys.stdin)["blocks"] if b.get("label")==sys.argv[1]), ""))' "$TASK-$ROLE"
}

cleanup() {
  local s wt
  s=$(team_session)
  if [[ -n "$s" ]] && ! lead down --task "$TASK" >/dev/null 2>&1; then
    # The lead wants a retrospective before down; this run's own note will do.
    printf '# Retrospective — %s\n\nClosed by scripts/prove-real-team.sh cleanup on a throwaway fixture.\n' "$TASK" >"$TEAM_HOME/cleanup-retro.md"
    if ! { lead retro --task "$TASK" --note "$TEAM_HOME/cleanup-retro.md" >/dev/null 2>&1 && lead down --task "$TASK" >/dev/null 2>&1; }; then
      echo "warning: team $TASK may still be up; close it with: REX_TEAM_HOME=$TEAM_HOME $TEAM_BIN down --task $TASK" >&2
    fi
  fi
  # The lead leaves its session open after down; this run created it, so close it.
  if [[ -n "$s" ]] && rexc session list --json | python3 -c 'import json,sys; sys.exit(0 if any(x["session_id"]==sys.argv[1] for x in json.load(sys.stdin)["sessions"]) else 1)' "$s"; then
    if ! rexc api call -s "$s" session.destroy "{\"session_id\":\"$s\"}" >/dev/null 2>&1; then echo "warning: could not close team session $s" >&2; fi
  fi
  if [[ -n "$FIXTURE" ]]; then
    # `down` keeps the writer's worktree; this throwaway's is ours to remove.
    wt="$HOME/.worktrees/$(basename "$FIXTURE")/$TASK-$ROLE"
    if [[ -d "$wt" ]] && ! git -C "$FIXTURE" worktree remove --force "$wt" >/dev/null 2>&1; then
      echo "warning: could not remove worktree $wt" >&2
    fi
    if [[ -d "$HOME/.worktrees/$(basename "$FIXTURE")" ]]; then rmdir "$HOME/.worktrees/$(basename "$FIXTURE")" 2>/dev/null || echo "warning: $HOME/.worktrees/$(basename "$FIXTURE") is not empty" >&2; fi
  fi
  if [[ -n "$DEMO_SESSION" ]] && ! rexc api call -s "$DEMO_SESSION" session.destroy "{\"session_id\":\"$DEMO_SESSION\"}" >/dev/null 2>&1; then
    echo "warning: could not close the demo session $DEMO_SESSION" >&2
  fi
  if [[ -n "$FIXTURE" && -d "$FIXTURE" ]]; then rm -rf "$FIXTURE"; fi
  if [[ -n "$TEAM_HOME" && -d "$TEAM_HOME" ]]; then rm -rf "$TEAM_HOME"; fi
  return 0
}

capture() {
  rexc -s "$DEMO_SESSION" capture -b "$TRELLIS_BLOCK" --format=html >"$out/$1.html"
  rexc -s "$DEMO_SESSION" capture -b "$TRELLIS_BLOCK" >"$out/$1.txt"
}

# wait_any STEP SECONDS PATTERN...: capture until one pattern shows; print it.
wait_any() {
  local step=$1 secs=$2 i p
  shift 2
  for ((i = 0; i < secs; i++)); do
    capture "$step"
    for p in "$@"; do
      if grep -q -- "$p" "$out/$step.txt"; then printf '%s' "$p"; return 0; fi
    done
    wait_s 1
  done
  echo "step $step: none of [$*] showed within ${secs}s; see $out/$step.txt" >&2
  exit 1
}

worker_state() {
  local st
  if ! st=$(rexc -s "$1" block call -b "$2" program_status 2>/dev/null); then echo unknown; return 0; fi
  printf '%s' "$st" | python3 -c 'import json,sys; r=json.load(sys.stdin)["records"]; print(r[0]["state"] if r else "none")'
}

# worker_question SESSION BLOCK: the kind and message of the worker's status.
worker_question() {
  local st
  if ! st=$(rexc -s "$1" block call -b "$2" program_status 2>/dev/null); then echo unknown; return 0; fi
  printf '%s' "$st" | python3 -c 'import json,sys; r=json.load(sys.stdin)["records"]; print("%s: %s" % (r[0].get("kind") or "-", r[0].get("msg") or "") if r else "none")'
}

# key_names SESSION BLOCK: "NAME:set|unset ..." for the API keys, never values.
# macOS hides other processes' environments from ps, so: a worker that prints
# its own key report (the fake) is read from its screen; otherwise a probe tab
# in the team's session reports the environment Rex starts workers with, with
# PATH as the control that the probe saw an environment at all ("probe:" prefix).
key_names() {
  local screen k res="" probe block_id
  screen=$(rexc -s "$1" capture -b "$2")
  if grep -q "ANTHROPIC_API_KEY: " <<<"$screen"; then
    for k in ANTHROPIC_API_KEY OPENAI_API_KEY XAI_API_KEY GEMINI_API_KEY GOOGLE_API_KEY GOOGLE_AI_API_KEY; do
      if grep -q "$k: set" <<<"$screen"; then res+="$k:set "; else res+="$k:unset "; fi
    done
    echo "${res% }"
    return 0
  fi
  # shellcheck disable=SC2016 # the probe's own shell expands these, not this one
  block_id=$(rexc -s "$1" run --json --focus=false --keep-open --label key-probe -- sh -c \
    'for k in PATH ANTHROPIC_API_KEY OPENAI_API_KEY XAI_API_KEY GEMINI_API_KEY GOOGLE_API_KEY GOOGLE_AI_API_KEY; do eval "v=\${$k:-}"; if [ -n "$v" ]; then echo "$k:set"; else echo "$k:unset"; fi; done' |
    python3 -c 'import json,sys; print(json.load(sys.stdin)["block_ids"][0])')
  wait_s 1.5
  probe=$(rexc -s "$1" capture -b "$block_id")
  if ! rexc -s "$1" block close "$block_id" >/dev/null 2>&1; then echo "warning: could not close probe $block_id" >&2; fi
  if ! grep -q "PATH:set" <<<"$probe"; then echo "unknown"; return 0; fi
  echo "probe: $(grep -E '_API_KEY:(set|unset)' <<<"$probe" | tr '\n' ' ' | sed 's/ $//')"
}

main() {
  [[ $# -eq 1 ]] || { echo "usage: scripts/prove-real-team.sh TEAM_BIN" >&2; exit 2; }
  [[ -n "${REX_BLOCK:-}" ]] || { echo "Run inside a Rex pane (REX_BLOCK is unset)." >&2; exit 1; }
  TEAM_BIN=$1
  [[ -x "$TEAM_BIN" ]] || { echo "$TEAM_BIN is not an executable team lead" >&2; exit 1; }
  cargo build --release -q --manifest-path "$root/Cargo.toml"
  mkdir -p "$out"
  trap cleanup EXIT

  FIXTURE=$("$root/scripts/make-team-fixture.sh" | python3 -c 'import json,sys; print(json.load(sys.stdin)["path"])')
  TEAM_HOME=$(mktemp -d "${TMPDIR:-/tmp}/trellis-team-home.XXXXXX")
  local created extra=()
  # The fake lead's not_ready switch reaches it only through the session's env.
  if [[ -n "${FAKE_TEAM_NOT_READY:-}" ]]; then extra+=(--env "FAKE_TEAM_NOT_READY=$FAKE_TEAM_NOT_READY"); fi
  if [[ -n "${FAKE_TEAM_LEAK_KEY:-}" ]]; then extra+=(--env "FAKE_TEAM_LEAK_KEY=$FAKE_TEAM_LEAK_KEY"); fi
  if [[ -n "${TRELLIS_TEAM_SAFE:-}" ]]; then extra+=(--env "TRELLIS_TEAM_SAFE=$TRELLIS_TEAM_SAFE"); fi
  created=$(rexc session new "trellis-proof-$$" --json --cwd "$FIXTURE" \
    --env "TRELLIS_TEAM_BIN=$TEAM_BIN" --env "TRELLIS_TEAM_HOME=$TEAM_HOME" \
    --env "TRELLIS_TEAM_AGENT=${TRELLIS_TEAM_AGENT:-claude}" ${extra[@]+"${extra[@]}"} -- \
    "$root/target/release/trellis" --team --select "$BEAN" "$FIXTURE")
  DEMO_SESSION=$(printf '%s' "$created" | python3 -c 'import json,sys; print(json.load(sys.stdin)["session_id"])')
  TRELLIS_BLOCK=$(printf '%s' "$created" | python3 -c 'import json,sys; print(json.load(sys.stdin)["initial_windows"][0]["block_ids"][0])')
  rexc -s "$DEMO_SESSION" block call -b "$TRELLIS_BLOCK" resize '{"columns":130,"rows":36}' >/dev/null
  wait_s 2

  rexc -s "$DEMO_SESSION" send -b "$TRELLIS_BLOCK" $'\r'
  local first resumed=false session worker
  first=$(wait_any proof-start "${START_WAIT:-240}" "Team started for prov" "prov's team needs you" "Could not start a team")
  [[ "$first" != "Could not start a team" ]] || { echo "the team did not start; see $out/proof-start.txt" >&2; exit 1; }
  session=$(team_session)
  [[ -n "$session" ]] || { echo "the lead reports no session for $TASK" >&2; exit 1; }
  if [[ "$first" == "prov's team needs you" ]]; then
    # A startup dialog: answer it only if it is the trust question, then resume.
    worker=$(worker_block "$session")
    [[ -n "$worker" ]] || { echo "partial team, and no worker tab to answer" >&2; exit 1; }
    rexc -s "$session" capture -b "$worker" >"$out/proof-dialog.txt"
    if ! grep -q -i "trust" "$out/proof-dialog.txt"; then
      echo "the worker waits on something other than the trust question; see $out/proof-dialog.txt" >&2
      exit 1
    fi
    # Claude's trust dialog defaults to "No, exit": move to "Yes", then confirm.
    rexc -s "$session" send -b "$worker" $'\e[B'
    wait_s 0.5
    rexc -s "$session" send -b "$worker" $'\r'
    wait_s 3
    if [[ -z "$(worker_block "$session")" ]]; then
      echo "the worker exited after the dialog was answered; see $out/proof-dialog.txt" >&2
      exit 1
    fi
    local i
    for ((i = 0; i < 90; i++)); do
      [[ "$(worker_state "$session" "$worker")" == "idle" ]] && break
      wait_s 1
    done
    wait_s 2
    rexc -s "$DEMO_SESSION" send -b "$TRELLIS_BLOCK" $'\r'
    wait_any proof-resumed "${START_WAIT:-240}" "Team started for prov" >/dev/null
    resumed=true
  fi
  worker=$(worker_block "$session")
  [[ -n "$worker" ]] || { echo "no worker tab labelled $TASK-$ROLE in $session" >&2; exit 1; }
  local keys
  keys=$(key_names "$session" "$worker")
  if [[ "$keys" == *":set"* ]]; then echo "the worker has an API key in its environment: $keys" >&2; exit 1; fi
  if [[ "$keys" == "unknown" ]]; then echo "could not read the worker's environment to check its API keys" >&2; exit 1; fi
  # Leads from 2.6.0 name each worker's block in status; trellis jumps by it.
  local status_block
  lead status --task "$TASK" >"$out/proof-status.json"
  status_block=$(python3 -c 'import json,sys; print((json.load(open(sys.argv[1])).get("workers") or {}).get(sys.argv[2], {}).get("block") or "absent")' "$out/proof-status.json" "$ROLE")
  if [[ "$status_block" != "absent" && "$status_block" != "$worker" ]]; then
    echo "status names block $status_block for $ROLE, but the worker tab is $worker" >&2
    exit 1
  fi

  # The worker's own row in the AGENTS panel, not the legend or the footer.
  wait_any proof-live 60 "prov  working" "prov  needs you" "prov  done" "prov  idle" >/dev/null
  rexc -s "$DEMO_SESSION" send -b "$TRELLIS_BLOCK" $'\r'
  wait_s 1.5
  capture proof-jumped
  local focused
  focused=$(rexc api call -s "$session" session.view | python3 -c 'import json,sys; d=json.load(sys.stdin); w=[w for w in d["windows"] if w["window_id"]==d["active_window_id"]][0]; print(w["focused_block_id"])')
  [[ "$focused" == "$worker" ]] || { echo "Enter did not focus the worker ($focused != $worker)" >&2; exit 1; }

  local state="" i answers=0 first_question="none"
  for ((i = 0; i < ${DONE_WAIT:-600}; i++)); do
    state=$(worker_state "$session" "$worker")
    if [[ "$state" == "done" ]]; then break; fi
    if [[ "$state" == "blocked" && "${PROOF_ANSWER:-1}" == 1 ]]; then
      if ((answers >= ${MAX_ANSWERS:-12})); then
        echo "the worker asked more than ${MAX_ANSWERS:-12} questions; see $out/proof-prompt*.txt" >&2
        exit 1
      fi
      if ((answers == 0)); then
        first_question=$(worker_question "$session" "$worker")
        rexc -s "$session" capture -b "$worker" >"$out/proof-prompt-worker.txt"
        wait_any proof-prompt 15 "prov  needs you" >/dev/null
      fi
      rexc -s "$session" send -b "$worker" $'\r'
      answers=$((answers + 1))
      wait_s 2
    fi
    wait_s 1
  done
  capture proof-finished
  local notes="absent" wt
  wt="$HOME/.worktrees/$(basename "$FIXTURE")/$TASK-$ROLE"
  if [[ -f "$wt/NOTES.md" ]]; then notes=$(head -1 "$wt/NOTES.md"); fi

  rexc -s "$DEMO_SESSION" send -b "$TRELLIS_BLOCK" X
  wait_s 0.3
  rexc -s "$DEMO_SESSION" send -b "$TRELLIS_BLOCK" X
  local closing retro=false
  closing=$(wait_any proof-close 60 "Closed prov's agent" "wants a retrospective first" "Could not close prov")
  if [[ "$closing" == "wants a retrospective first" ]]; then
    # The lead refuses down until a retrospective is saved; X X again saves trellis's closing note.
    retro=true
    rexc -s "$DEMO_SESSION" send -b "$TRELLIS_BLOCK" X
    wait_s 0.3
    rexc -s "$DEMO_SESSION" send -b "$TRELLIS_BLOCK" X
    closing=$(wait_any proof-closed 60 "Closed prov's agent" "Could not close prov")
  fi
  [[ "$closing" == "Closed prov's agent" ]] || { echo "closing the team failed; see $out/proof-close*.txt" >&2; exit 1; }
  if rexc session list --json | python3 -c 'import json,sys; sys.exit(0 if any(s["session_id"]==sys.argv[1] for s in json.load(sys.stdin)["sessions"]) else 1)' "$session"; then
    echo "X X left the team session $session up" >&2
    exit 1
  fi
  python3 -c 'import json,sys; print(json.dumps({"ok": True, "team_bin": sys.argv[1], "resumed_after_dialog": sys.argv[2] == "true", "worker_keys": sys.argv[3], "final_state": sys.argv[4], "notes_md": sys.argv[5], "retro_saved_on_close": sys.argv[6] == "true", "status_block": "matches the worker" if sys.argv[7] != "absent" else "absent", "prompts_answered": int(sys.argv[8]), "first_prompt": sys.argv[9], "captures": "docs/captures/proof-*"}))' \
    "$TEAM_BIN" "$resumed" "$keys" "$state" "$notes" "$retro" "$status_block" "$answers" "$first_question"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  main "$@"
fi

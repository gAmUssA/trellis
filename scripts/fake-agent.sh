#!/usr/bin/env bash
# A stand-in for a coding agent, for demos and tests. It never calls a model.
# Usage: scripts/fake-agent.sh BEAN_ID [TITLE...]
# It reports Program Status (OSC 7501) the way a real agent would:
#   working -> blocked (kind=permission, waits for Enter) -> working -> done (waits for Enter, then exits 0).
# Env: FAKE_AGENT_STEP seconds per working phase (default 4);
#      FAKE_AGENT_AUTO=1 skips both waits (for tests);
#      FAKE_AGENT_WAIT_BRIEF=1 first reports idle and waits for one line (a brief), as a team worker does;
#      FAKE_AGENT_DIALOG=1 starts with a blocked "Trust this folder?" question answered by one line.
# It prints whether each API-key variable is set or unset, never a value.
set -euo pipefail

readonly KEYS=(ANTHROPIC_API_KEY OPENAI_API_KEY XAI_API_KEY GEMINI_API_KEY GOOGLE_API_KEY GOOGLE_AI_API_KEY)

b64() { printf '%s' "$1" | base64 | tr -d '\n'; }

# status STATE [KIND] MESSAGE
status() {
  local state=$1 kind="" msg
  if [[ $# -eq 3 ]]; then kind=":kind=$2"; msg=$3; else msg=$2; fi
  printf '\033]7501;state=%s%s:app=fake-agent:msg=%s\033\134' "$state" "$kind" "$(b64 "$msg")"
}

pause() {
  if [[ "${FAKE_AGENT_AUTO:-0}" == 1 ]]; then return 0; fi
  local _line
  # End of input (no terminal attached) just ends the wait.
  if ! read -r _line; then return 0; fi
}

work() {
  local step=${FAKE_AGENT_STEP:-4} i
  for i in 1 2 3; do
    printf '  … %s (%d/3)\n' "$1" "$i"
    perl -e 'select(undef,undef,undef,$ARGV[0])' "$(perl -e 'print $ARGV[0]/3' "$step")"
  done
}

main() {
  if [[ $# -lt 1 ]]; then
    echo "usage: scripts/fake-agent.sh BEAN_ID [TITLE...]" >&2
    exit 2
  fi
  local bean=$1
  shift
  local title="${*:-untitled}"

  printf '\033]0;fake agent · %s\007' "$bean"
  printf 'fake agent for %s\n  %s\n\n' "$bean" "$title"
  local k
  for k in "${KEYS[@]}"; do
    if [[ -n "${!k+x}" ]]; then printf '  %s: set\n' "$k"; else printf '  %s: unset\n' "$k"; fi
  done
  printf '\n'

  if [[ "${FAKE_AGENT_DIALOG:-0}" == 1 ]]; then
    status blocked question "Trust this folder?"
    printf 'Trust this folder? Press Enter to trust it.\n'
    pause
  fi
  if [[ "${FAKE_AGENT_WAIT_BRIEF:-0}" == 1 ]]; then
    status idle "Waiting for a brief"
    printf 'Waiting for a brief…\n'
    local brief=""
    if ! read -r brief; then brief=""; fi
    printf 'Brief received: %s\n\n' "${brief:0:60}"
  fi
  status working "Reading $bean"
  work "reading the bean"
  status blocked permission "Allow edits for $bean?"
  printf '\nNeeds you: allow edits for %s? Press Enter to allow.\n' "$bean"
  pause
  status working "Editing for $bean"
  work "editing"
  status "done" "Finished $bean"
  printf '\nDone with %s. Press Enter to close.\n' "$bean"
  pause
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  main "$@"
fi

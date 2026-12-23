#!/usr/bin/env bash
# Purpose: Feed CRAPy findings back to Claude Code after Edit, Write, MultiEdit or Bash.
# Invariants: Only hook JSON reaches stdout. A failed check never fails the edit.
# Set E1_HOOK_LOG to an absolute path outside the trial repo so scoring ignores it.
# Verify: python3 -I benchmark/test_agent_hook.py -v

if [[ ${E1_HOOK_LOG:-} == /* ]]; then
    if [[ -n ${EPOCHREALTIME:-} ]]; then
        E1_HOOK_STARTED=$EPOCHREALTIME
    elif [[ $OSTYPE == darwin* ]]; then
        E1_HOOK_STARTED=$(/bin/zsh -fc 'zmodload zsh/datetime && print -r -- $EPOCHREALTIME' 2>/dev/null)
    else
        E1_HOOK_STARTED=$(date +%s.%N 2>/dev/null)
    fi
    export E1_HOOK_STARTED
fi

python3 -I "$(dirname "$0")/agent-output.py" --hook 2>/dev/null || exit 0

#!/usr/bin/env bash
# Purpose: Feed CRAPy findings back to Claude Code after Edit and Write.
# Invariants: Only hook JSON reaches stdout. A failed check never fails the edit.
# Verify: python3 -I benchmark/test_agent_hook.py -v

if [[ -n ${E1_HOOK_LOG:-} ]]; then
    export E1_HOOK_STARTED="${EPOCHREALTIME:-$(date +%s.%N 2>/dev/null)}"
fi

python3 -I "$(dirname "$0")/agent-output.py" --hook 2>/dev/null || exit 0

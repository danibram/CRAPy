#!/usr/bin/env python3
# Purpose: Give the E1 agent a location and a fix hint for each worsening.
# Invariants: Only worsened limits count. An unverified scan takes precedence.
# Verify: python3 -I benchmark/test_agent_hook.py -v

import json
import os
import subprocess
import sys
from pathlib import Path


HINTS = {
    "code_lines": "Move a distinct step into a named helper.",
    "cognitive": "Name complex conditions and handle exceptional cases early.",
    "cyclomatic": "Combine cases that follow the same path.",
    "identical_branches": "Merge identical branches or fix the branch that should differ.",
    "max_boolean_operators": "Extract related checks into a named predicate.",
    "nesting": "Use an early return or continue to flatten the inner block.",
    "parameters": "Group related arguments into a record.",
    "exits": "Combine exits that return the same result.",
    "fan_out": "Move related calls behind a single operation.",
    "maintainability": "Separate decision logic from data processing.",
    "halstead_volume": "Compute repeated expressions once and reuse the result.",
    "halstead_difficulty": "Break complex expressions into named intermediate values.",
    "crap": "Test uncovered branches and simplify the decision paths.",
}
CODE_SUFFIXES = {".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".py", ".rs", ".go", ".java", ".cs"}
MAX_FINDINGS = 3


def number(value):
    if value is None:
        return "new"
    if isinstance(value, float) and value.is_integer():
        return str(int(value))
    return str(value)


def finding(change):
    metric = change["metric"]
    hint = HINTS.get(metric, "Check the reported limit at the evidence line.")
    line = (
        f"{change['path']}:{change['evidence_line']} {change['function']} {metric} "
        f"{number(change['before'])} -> {number(change['after'])} "
        f"(limit {number(change['limit'])}) Hint: {hint}"
    )
    return " ".join(line.splitlines())


def feedback(report):
    comparison = report.get("comparison", report)
    if "unverified" in (report.get("verdict"), comparison.get("verdict")):
        errors = report.get("errors") or comparison.get("errors") or ["unknown error"]
        return f"CRAPy could not verify the change: {errors[0]}"

    changes = [change for change in comparison.get("changes", []) if change["worsened"]]
    lines = [finding(change) for change in changes[:MAX_FINDINGS]]
    if len(changes) > MAX_FINDINGS:
        lines.append(f"and {len(changes) - MAX_FINDINGS} more")
    return "\n".join(lines)


def edit_root(event):
    if event.get("hook_event_name", "PostToolUse") != "PostToolUse":
        return None
    if event.get("tool_name") not in ("Edit", "Write"):
        return None
    cwd = Path(event["cwd"])
    path = cwd / event["tool_input"]["file_path"]
    if path.suffix.lower() not in CODE_SUFFIXES:
        return None
    result = subprocess.run(
        ["git", "rev-parse", "--show-toplevel"], cwd=cwd, capture_output=True, timeout=5
    )
    if result.returncode:
        return None
    root = Path(os.fsdecode(result.stdout.removesuffix(b"\n"))).resolve()
    return root if path.resolve().is_relative_to(root) else None


def check_repo(root):
    crapy = os.environ.get("CRAPY") or "crapy"
    try:
        result = subprocess.run(
            [crapy, ".", "--diff=HEAD", "--ratchet", "--json"],
            cwd=root,
            capture_output=True,
            timeout=30,
        )
        return feedback(json.loads(result.stdout))
    except (OSError, subprocess.TimeoutExpired, ValueError) as error:
        return f"CRAPy could not verify the change: {error}"


def post_tool_use(event):
    root = edit_root(event)
    if root is None:
        return
    context = check_repo(root)
    if context:
        output = {"hookEventName": "PostToolUse", "additionalContext": context}
        print(json.dumps({"hookSpecificOutput": output}))


if __name__ == "__main__":
    if sys.argv[1:] == ["--hook"]:
        post_tool_use(json.load(sys.stdin))
    else:
        message = feedback(json.load(sys.stdin))
        if message:
            print(message)

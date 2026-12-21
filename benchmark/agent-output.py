#!/usr/bin/env python3
# Purpose: Give the E1 agent a location and a fix hint for each worsening.
# Invariants: Only worsened limits count. An unverified scan takes precedence.
# Verify: python3 -I benchmark/test_agent_hook.py -v

import json
import os
import stat
import subprocess
import sys
import time
from datetime import datetime, timezone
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


def repo_root(cwd):
    result = subprocess.run(
        ["git", "rev-parse", "--show-toplevel"], cwd=cwd, capture_output=True, timeout=5
    )
    if result.returncode:
        return None
    return Path(os.fsdecode(result.stdout.removesuffix(b"\n"))).resolve()


def is_code(path):
    return path.suffix.lower() in CODE_SUFFIXES


def has_code_changes(root):
    for args in (
        ["diff", "--name-only", "-z", "HEAD", "--"],
        ["ls-files", "--others", "--exclude-standard", "-z"],
    ):
        result = subprocess.run(["git", *args], cwd=root, capture_output=True, timeout=5)
        paths = os.fsdecode(result.stdout).split("\0")
        if not result.returncode and any(is_code(Path(path)) for path in paths):
            return True
    return False


def edit_root(event):
    if event.get("hook_event_name", "PostToolUse") != "PostToolUse":
        return None
    tool = event.get("tool_name")
    cwd = Path(event["cwd"])
    if tool == "Bash":
        root = repo_root(cwd)
        return root if root and has_code_changes(root) else None
    if tool not in ("Edit", "Write", "MultiEdit"):
        return None
    path = cwd / event["tool_input"]["file_path"]
    if not is_code(path):
        return None
    root = repo_root(cwd)
    return root if root and path.resolve().is_relative_to(root) else None


def run_crapy(root, record):
    crapy = os.environ.get("CRAPY") or "crapy"
    record["crapy_attempted"] = True
    started = time.monotonic()
    try:
        result = subprocess.run(
            [crapy, ".", "--diff=HEAD", "--ratchet", "--json"],
            cwd=root,
            capture_output=True,
            timeout=30,
        )
        record["exit"] = result.returncode
        return result
    finally:
        record["crapy_seconds"] = time.monotonic() - started


def check_repo(root, record):
    try:
        result = run_crapy(root, record)
        return feedback(json.loads(result.stdout))
    except (OSError, subprocess.TimeoutExpired, ValueError) as error:
        return f"CRAPy could not verify the change: {error}"


def append_log(record, started):
    path = Path(os.environ.get("E1_HOOK_LOG", ""))
    if not path.is_absolute():
        return
    record["seconds"] = time.monotonic() - started
    try:
        flags = os.O_WRONLY | os.O_CREAT | os.O_APPEND | os.O_NONBLOCK
        with os.fdopen(os.open(path, flags, 0o600), "ab", buffering=0) as log:
            target = os.fstat(log.fileno())
            if not stat.S_ISREG(target.st_mode) or os.path.samestat(target, os.fstat(1)):
                return
            log.write((json.dumps(record) + "\n").encode())
    except OSError:
        pass


def post_tool_use(event, record):
    record["tool"] = event.get("tool_name", "")
    record["file"] = event.get("tool_input", {}).get("file_path", "")
    root = edit_root(event)
    if root is None:
        return
    context = check_repo(root, record)
    if context:
        output = {"hookEventName": "PostToolUse", "additionalContext": context}
        print(json.dumps({"hookSpecificOutput": output}), flush=True)
        record["additionalContext"] = context


def hook_start():
    now = datetime.now(timezone.utc)
    stamp = os.environ.pop("E1_HOOK_STARTED", "")
    try:
        return datetime.fromtimestamp(float(stamp), timezone.utc) if stamp else now
    except (ValueError, OverflowError, OSError):
        return now


def hook():
    at = hook_start()
    started = time.monotonic() - max(0, time.time() - at.timestamp())
    record = {
        "at": at.isoformat(),
        "tool": "",
        "file": "",
        "crapy_attempted": False,
        "crapy_seconds": 0.0,
        "exit": None,
        "additionalContext": "",
    }
    try:
        post_tool_use(json.load(sys.stdin), record)
    finally:
        append_log(record, started)


if __name__ == "__main__":
    if sys.argv[1:] == ["--hook"]:
        hook()
    else:
        message = feedback(json.load(sys.stdin))
        if message:
            print(message)

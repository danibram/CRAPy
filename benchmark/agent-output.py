#!/usr/bin/env python3
# Purpose: Give the E1 agent a location and a fix hint for each worsening.
# Invariants: Only worsened limits count. An unverified scan takes precedence.
# Verify: python3 -I benchmark/test_agent_hook.py -v

import hashlib
import json
import os
import stat
import subprocess
import sys
import tempfile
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


def unverified(error):
    detail = " ".join(str(error).splitlines()).strip() or "unknown error"
    return f"CRAPy could not verify the change: {detail}"


def feedback(report):
    comparison = report.get("comparison") or report
    if "unverified" in (report.get("verdict"), comparison.get("verdict")):
        errors = report.get("errors") or comparison.get("errors") or ["unknown error"]
        return unverified(errors[0])

    changes = [change for change in comparison["changes"] if change["worsened"]]
    lines = [finding(change) for change in changes[:MAX_FINDINGS]]
    if len(changes) > MAX_FINDINGS:
        lines[-1] += f" | and {len(changes) - MAX_FINDINGS} more"
    return "\n".join(lines)


def read_feedback(data):
    try:
        return feedback(json.loads(data))
    except (ValueError, AttributeError, KeyError, TypeError):
        return unverified("invalid or incomplete CRAPy report")


def git(cwd, *args):
    result = subprocess.run(["git", *args], cwd=cwd, capture_output=True, timeout=5, check=True)
    return os.fsdecode(result.stdout)


def is_code(path):
    return path.suffix.lower() in CODE_SUFFIXES


def fingerprint(path, root):
    if not path.resolve().is_relative_to(root) or not path.is_file():
        return "absent"
    digest = hashlib.sha256()
    with path.open("rb") as source:
        while chunk := source.read(64 * 1024):
            digest.update(chunk)
    return digest.hexdigest()


def changed_code_files(root):
    tracked = git(root, "diff", "--name-only", "--no-renames", "-z", "HEAD", "--")
    untracked = git(root, "ls-files", "--others", "--exclude-standard", "-z")
    return {name for name in (tracked + untracked).split("\0") if is_code(Path(name))}


def code_snapshot(root):
    return {name: fingerprint(root / name, root) for name in changed_code_files(root)}


def previous_snapshot(path):
    if not path.is_file() or path.is_symlink():
        return {}
    try:
        previous = json.loads(path.read_bytes())
    except ValueError:
        return {}
    if not isinstance(previous, dict) or not isinstance(previous.get("files"), dict):
        return {}
    return previous


def save_snapshot(path, state):
    with tempfile.TemporaryDirectory(dir=path.parent) as tmp:
        pending = Path(tmp) / path.name
        pending.write_text(json.dumps(state))
        pending.replace(path)


def update_snapshot(root, session):
    directory, head = git(root, "rev-parse", "--absolute-git-dir", "HEAD").rstrip("\n").rsplit("\n", 1)
    path = Path(directory) / "e1-hook-state.json"
    previous = previous_snapshot(path)
    same_base = previous.get("session") == session and previous.get("head") == head
    before = previous.get("files", {}) if same_base else {}
    current = code_snapshot(root)
    changed = sorted(
        name for name in before.keys() | current.keys() if before.get(name) != current.get(name)
    )
    if changed or (previous and not same_base):
        save_snapshot(path, {"session": session, "head": head, "files": current})
    return changed, bool(current)


def should_scan(root, event, record):
    try:
        changed, has_diff = update_snapshot(root, event.get("session_id"))
    except Exception as error:
        record["snapshot_error"] = str(error) or type(error).__name__
        if record["tool"] != "Bash":
            return True
        changed = sorted(changed_code_files(root))
        has_diff = bool(changed)
    if record["tool"] != "Bash":
        return True
    record["changed_files"] = changed
    record["file"] = ", ".join(changed)
    if not changed or not has_diff:
        record["reason"] = "no new code changes" if not changed else "no code diff against HEAD"
        return False
    return True


def edit_root(event, record):
    if event.get("hook_event_name", "PostToolUse") != "PostToolUse":
        record["reason"] = "expected PostToolUse"
        return None
    if record["tool"] not in ("Edit", "Write", "MultiEdit", "Bash"):
        record["reason"] = "missing or unsupported tool_name"
        return None
    cwd = event.get("cwd")
    if not isinstance(cwd, str) or not cwd:
        record["reason"] = "missing or invalid cwd"
        return None
    try:
        root = Path(git(cwd, "rev-parse", "--show-toplevel").removesuffix("\n")).resolve()
    except subprocess.CalledProcessError:
        record["reason"] = "cwd outside Git repository"
        return None
    if record["tool"] == "Bash":
        return root
    return root if valid_edit(Path(cwd), root, record) else None


def valid_edit(cwd, root, record):
    name = record["file"]
    if not isinstance(name, str) or not name:
        record["reason"] = "missing or invalid tool_input.file_path"
        return False
    path = cwd / name
    if not is_code(path):
        record["reason"] = "non-code file"
        return False
    if not path.resolve().is_relative_to(root):
        record["reason"] = "file outside repository"
        return False
    return True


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
    except (OSError, subprocess.TimeoutExpired) as error:
        return unverified(error)
    return read_feedback(result.stdout)


def append_log(record, started):
    path = Path(os.environ.get("E1_HOOK_LOG", ""))
    if not path.is_absolute():
        return
    record["seconds"] = time.monotonic() - started
    try:
        flags = os.O_WRONLY | os.O_CREAT | os.O_APPEND | os.O_NONBLOCK | os.O_NOFOLLOW
        with os.fdopen(os.open(path, flags, 0o600), "ab", buffering=0) as log:
            target = os.fstat(log.fileno())
            if not stat.S_ISREG(target.st_mode) or target.st_nlink != 1:
                return
            if os.path.samestat(target, os.fstat(1)):
                return
            log.write((json.dumps(record) + "\n").encode())
    except OSError:
        pass


def post_tool_use(event, record):
    if not isinstance(event, dict):
        record["reason"] = "expected a JSON object"
        return
    record["tool"] = event.get("tool_name", "")
    inputs = event.get("tool_input")
    if isinstance(inputs, dict):
        record["file"] = inputs.get("file_path", "")
    root = edit_root(event, record)
    if root is None or not should_scan(root, event, record):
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
    except Exception as error:
        record["reason"] = str(error) or type(error).__name__
    finally:
        append_log(record, started)


if __name__ == "__main__":
    if sys.argv[1:] == ["--hook"]:
        hook()
    else:
        message = read_feedback(sys.stdin.buffer.read())
        if message:
            print(message)

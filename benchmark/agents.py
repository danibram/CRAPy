# Purpose: Run the paired E1 trials for MCP, the CLI Skill and the edit hook.
# Invariants: Each trial starts from the task's base tree. Only files and tests decide the score.
# Verify: CRAPY="$PWD/target/debug/crapy" python3 -I benchmark/test_agents.py -v

import argparse
import hashlib
import json
import math
import os
import shlex
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from collections import Counter
from contextlib import contextmanager
from datetime import datetime, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
MODES = ("mcp", "skill", "hook")
TOKEN_KEYS = {
    "input": "input_tokens",
    "output": "output_tokens",
    "cache_read": "cache_read_input_tokens",
    "cache_write": "cache_creation_input_tokens",
}


def load_tasks():
    tasks = {}
    for path in (HERE / "agent-tasks").glob("*/task.json"):
        task = json.loads(path.read_text())
        tasks[task["id"]] = task | {"dir": path.parent}
    if len(tasks) != 15:
        raise ValueError("E1 requires 15 distinct tasks")
    return tasks


def plan(tasks):
    return [
        {"order": 3 * i + p + 1, "task": name, "mode": MODES[(i + p) % 3], "position": p}
        for i, name in enumerate(sorted(tasks))
        for p in range(3)
    ]


def metadata(task):
    return {"language": task["language"], "prompt_sha256": hashlib.sha256(task["prompt"].encode()).hexdigest()}


def git(work, *args):
    command = ["git", "-c", "user.name=e1", "-c", "user.email=e1@example.com", "-c", "commit.gpgsign=false"]
    return subprocess.check_output([*command, *args], cwd=work, env=trial_env())


def trial_env():
    return {k: v for k, v in os.environ.items() if not k.startswith("GIT_") and k not in ("CRAPY", "E1_HOOK_LOG")}


@contextmanager
def trial_repo(out, trial):
    archive = out / "work" / "{order:02d}-{task}-{mode}".format(**trial)
    archive.parent.mkdir(parents=True, exist_ok=True)
    if archive.exists():
        interrupted = tempfile.mkdtemp(prefix="interrupted-", dir=archive.parent)
        archive.rename(Path(interrupted) / archive.name)
    with tempfile.TemporaryDirectory(prefix="e1-") as parent:
        work = Path(parent).resolve() / "repo"
        try:
            yield work
        finally:
            if work.exists():
                shutil.move(work, archive)


def checkout(work, task):
    shutil.copytree(task["dir"] / "repo", work)
    git(work, "init", "-q", "-b", "main")
    git(work, "add", "-f", ".")
    git(work, "commit", "-qm", "base")
    with (work / ".git/info/exclude").open("a") as exclude:
        exclude.write("\n.e1/\n.claude/\n")


def agent_paths(work):
    # Keep tools that share a bin directory with a system installation of CRAPy.
    paths = []
    for entry in dict.fromkeys(os.get_exec_path()):
        directory = Path(entry).absolute()
        if (directory / "crapy").is_file():
            filtered = work / ".e1" / f"bin-{len(paths)}"
            filtered.mkdir()
            for tool in directory.iterdir():
                if tool.name != "crapy" and tool.is_file() and os.access(tool, os.X_OK):
                    (filtered / tool.name).symlink_to(tool)
            directory = filtered
        paths.append(str(directory))
    return paths


def configure(work, mode, crapy, out):
    hidden = [str(out / "work"), str(HERE / "agent-tasks")]
    settings = {
        "sandbox": {
            "enabled": True, "autoAllowBashIfSandboxed": True, "allowUnsandboxedCommands": False,
            "filesystem": {"denyRead": hidden},
        },
        "permissions": {"deny": [f"Read(/{path}/**)" for path in hidden]},
    }
    (work / ".claude").mkdir()
    (work / ".e1").mkdir()
    paths = agent_paths(work)
    extra = []
    if mode == "mcp":
        config = work / ".e1/mcp.json"
        server = {"command": crapy, "args": ["mcp"]}
        config.write_text(json.dumps({"mcpServers": {"crapy": server}}))
        extra = ["--mcp-config", str(config), "--allowedTools", "mcp__crapy"]
    elif mode == "skill":
        skill = work / ".claude/skills/crapy"
        skill.mkdir(parents=True)
        shutil.copyfile(ROOT / "examples/agents/SKILL.md", skill / "SKILL.md")
        (work / ".e1/crapy").symlink_to(crapy)
        paths.insert(0, str(work / ".e1"))
    else:
        command = shlex.join([
            "env", f"CRAPY={crapy}", f"E1_HOOK_LOG={work / '.e1/hook.jsonl'}", str(HERE / "agent-hook.sh")
        ])
        hook = {"type": "command", "command": command}
        settings["hooks"] = {"PostToolUse": [{"matcher": "Edit|Write|MultiEdit|Bash", "hooks": [hook]}]}
    (work / ".claude/settings.json").write_text(json.dumps(settings))
    return dict(trial_env(), PWD=str(work), PATH=os.pathsep.join(paths)), extra


def missing_usage(record):
    return record["usd"] is None or None in record["tokens"].values()


def metrics(result, exit_code, tool_calls):
    usage = result.get("usage")
    if not isinstance(usage, dict):
        usage = {}
    record = {
        "tokens": {key: usage.get(field) for key, field in TOKEN_KEYS.items()},
        "usd": result.get("total_cost_usd"),
        "turns": result.get("num_turns", 0),
        "exit_code": exit_code,
        "is_error": result.get("is_error", exit_code != 0),
        "permission_denials": len(result.get("permission_denials") or []),
        "tool_calls": tool_calls,
    }
    if missing_usage(record):
        record.update(usage_unknown=True, is_error=True)
    return record


def events(lines):
    for line in lines:
        try:
            event = json.loads(line)
        except ValueError:
            continue
        if isinstance(event, dict):
            yield event


def tool_names(blocks):
    for block in blocks:
        match block:
            case {"type": "tool_use", "name": str(name)} if name:
                yield name


def live_lines(process, stream, timeout):
    # Claude writes directly to the archive, including any output during shutdown.
    deadline = time.monotonic() + timeout
    pending = bytearray()
    while process.poll() is None:
        if time.monotonic() >= deadline:
            raise subprocess.TimeoutExpired(process.args, timeout)
        pending.extend(stream.readline())
        if pending.endswith(b"\n"):
            yield pending
            pending = bytearray()
        else:
            time.sleep(0.01)
    if pending:
        yield pending + stream.readline()
    yield from stream


def stop_group(process):
    try:
        os.killpg(process.pid, signal.SIGTERM)
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            process.poll()
            os.killpg(process.pid, 0)
            time.sleep(0.05)
        os.killpg(process.pid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError):
        # macOS returns EPERM when only zombies remain in the group.
        pass
    finally:
        process.wait(timeout=5)


def first_result(lines, calls):
    for event in events(lines):
        match event:
            case {"type": "result"}:
                return event
            case {"type": "assistant", "message": {"content": list(blocks)}}:
                calls.update(tool_names(blocks))
    return {}


def stream_metrics(process, stream, timeout=1200):
    calls = Counter()
    try:
        result = first_result(live_lines(process, stream, timeout), calls)
        timed_out = False
    except subprocess.TimeoutExpired:
        result, timed_out = {}, True
    finally:
        finished = time.monotonic()
        try:
            stop_group(process)
        except (OSError, subprocess.SubprocessError) as error:
            print(f"Could not stop agent group {process.pid}. {error}", file=sys.stderr)
    exit_code = process.returncode if process.returncode is not None else 1
    return metrics(result, 124 if timed_out else exit_code, calls), finished


def hook_metrics(work, mode):
    path = work / ".e1/hook.jsonl"
    durations = []
    if mode == "hook" and path.is_file():
        with path.open("rb") as stream:
            durations = [e["seconds"] for e in events(stream) if valid_amount(e.get("seconds"))]
    return {"hook_calls": len(durations), "hook_seconds": math.fsum(durations)}


def invoke(args, task, work, env, extra):
    if args.agent == "fake":
        overlay = os.environ.get("E1_FAKE", "solution")
        if overlay in ("solution", "mutant"):
            shutil.copytree(task["dir"] / overlay, work, dirs_exist_ok=True)
        elif overlay != "idle":
            raise ValueError(f"Unknown E1_FAKE value {overlay!r}")
        result = metrics({"usage": dict.fromkeys(TOKEN_KEYS.values(), 0), "total_cost_usd": 0}, 0, {})
        return result, time.monotonic()

    command = [
        shutil.which("claude") or "claude", "-p", task["prompt"], "--setting-sources", "project",
        "--strict-mcp-config", "--no-session-persistence", "--permission-mode", "acceptEdits",
        "--output-format", "stream-json", "--verbose", "--disallowedTools", "Task Agent WebFetch WebSearch",
        "--model", args.model, "--max-budget-usd", args.budget_usd, *extra,
    ]
    path = work / ".e1/agent.jsonl"
    with path.open("wb") as output, path.open("rb") as stream, (work / ".e1/agent.stderr").open("wb") as errors:
        # stream_metrics bounds the wait during shutdown. Popen.__exit__ would wait again without a timeout.
        process = subprocess.Popen(
            command, cwd=work, env=env, stdin=subprocess.DEVNULL, stdout=output, stderr=errors,
            start_new_session=True,
        )
        return stream_metrics(process, stream)


def crapy_report(work, crapy, *args):
    run = subprocess.run([crapy, *args, "--json"], cwd=work, capture_output=True, timeout=60)
    report = json.loads(run.stdout)
    if run.returncode not in (0, 1) or report["verdict"] == "unverified":
        raise ValueError(f"CRAPy could not verify {work}. {report.get('errors')}")
    return report


def target_cleared(work, crapy, task):
    if not (work / task["file"]).is_file():
        return False
    report = crapy_report(work, crapy, task["file"], "--functions")
    names = {fn["name"] for file in report["files"] for fn in file.get("functions", [])}
    findings = {(f["function"], f["metric"]) for f in report["findings"]}
    return task["function"] in names and (task["function"], task["rule"]) not in findings


def tests_pass(work, task):
    # Run the original tests even when the agent edited or deleted them.
    ignore = shutil.ignore_patterns(".git", ".e1", ".claude", "target", "__pycache__", "node_modules",
                                    "test_*.py", "*.test.ts", "tests")
    with tempfile.TemporaryDirectory(prefix="e1-tests-") as temp:
        shutil.copytree(work, temp, dirs_exist_ok=True, symlinks=True, ignore=ignore)
        base = task["dir"] / "repo"
        for pattern in ("test_*.py", "*.test.ts", "tests/*"):
            for test in base.glob(pattern):
                dest = Path(temp) / test.relative_to(base)
                dest.parent.mkdir(exist_ok=True)
                shutil.copyfile(test, dest)
        return run_tests(temp, task["test"])


def run_tests(work, command):
    try:
        run = subprocess.run(shlex.split(command), cwd=work, capture_output=True, timeout=600)
        return run.returncode == 0
    except subprocess.TimeoutExpired:
        return False


def score(work, crapy, task):
    status = git(work, "status", "--porcelain=v1", "--no-renames", "-z", "--untracked-files=all")
    files = sorted(os.fsdecode(line[3:]) for line in status.split(b"\0") if line)
    cleared = target_cleared(work, crapy, task)
    report = crapy_report(work, crapy, ".", "--diff=HEAD", "--ratchet")
    worse = [c for c in report["comparison"]["changes"] if c["worsened"]]
    passed = tests_pass(work, task)
    return {
        "tests_pass": passed,
        "target_cleared": cleared,
        "new_findings": ["{path}:{evidence_line} {function} {metric}".format(**c) for c in worse],
        "missed_edits": len(set(files).intersection(c["path"] for c in worse)),
        "changed_files": files,
        "solved": passed and cleared and not worse,
    }


def execute(args, trial, task, crapy, work):
    started_at = datetime.now(timezone.utc).isoformat()
    start = time.monotonic()
    checkout(work, task)
    env, extra = configure(work, trial["mode"], crapy, args.out)
    ready = time.monotonic()
    result, finished = invoke(args, task, work, env, extra)
    result.update(hook_metrics(work, trial["mode"]))
    return trial | metadata(task) | result | score(work, crapy, task) | {
        "started_at": started_at, "setup_seconds": ready - start, "elapsed_seconds": finished - ready,
    }


def valid_count(value):
    return type(value) is int and value >= 0


def valid_amount(value):
    return type(value) in (int, float) and math.isfinite(value) and value >= 0


def valid_usage(record):
    tokens = record["tokens"]
    usd = record["usd"]
    missing = missing_usage(record)
    if record.get("usage_unknown", False) is not missing:
        return False
    if missing and (record["agent"] != "claude" or not record["is_error"]):
        return False
    return (usd is None or valid_amount(usd)) and all(n is None or valid_count(n) for n in tokens.values())


def valid_activity(record):
    calls = record.get("tool_calls", {})
    hooks = record.get("hook_calls", 0)
    seconds = record.get("hook_seconds", 0)
    if record["mode"] != "hook" and (hooks or seconds):
        return False
    return (
        valid_count(hooks) and valid_amount(seconds) and isinstance(calls, dict)
        and all(name and valid_count(n) for name, n in calls.items())
    )


def valid_measurements(record):
    datetime.fromisoformat(record["started_at"])
    tokens = record["tokens"]
    if not isinstance(tokens, dict) or tokens.keys() != TOKEN_KEYS.keys():
        return False
    if not valid_usage(record) or not valid_activity(record):
        return False
    return (
        all(valid_amount(record[k]) for k in ("setup_seconds", "elapsed_seconds"))
        and all(valid_count(record[k]) for k in ("permission_denials", "turns"))
        and type(record["exit_code"]) is int and type(record["is_error"]) is bool
    )


def text_list(items):
    return isinstance(items, list) and all(isinstance(s, str) and s for s in items)


def valid_score(record):
    if not text_list(record["changed_files"]) or not text_list(record["new_findings"]):
        return False
    if not all(type(record[k]) is bool for k in ("tests_pass", "target_cleared", "solved")):
        return False
    solved = record["tests_pass"] and record["target_cleared"] and not record["new_findings"]
    return (
        record["solved"] == solved and valid_count(record["missed_edits"])
        and record["missed_edits"] <= min(len(record["changed_files"]), len(record["new_findings"]))
    )


def identity(record):
    return record["agent"], record["model"], record["crapy_version"]


def validate(record, expected):
    if not all(valid_count(record[k]) for k in ("order", "position")) or not expected.items() <= record.items():
        raise ValueError("Record does not match the plan or prompt")
    if record["agent"] not in ("claude", "fake") or not all(isinstance(v, str) and v for v in identity(record)):
        raise ValueError("Invalid agent, model or CRAPy version")
    if not valid_measurements(record) or not valid_score(record):
        raise ValueError("Invalid measurements or score")


def read_records(path, trials, tasks):
    done = set()
    study = None
    if not path.exists():
        return done, study
    expected = {t["order"]: t | metadata(tasks[t["task"]]) for t in trials}
    errors = []
    for line_no, line in enumerate(path.read_text().splitlines(), 1):
        try:
            record = json.loads(line)
            order = record["order"]
            validate(record, expected[order])
            if order in done or (study and study != identity(record)):
                raise ValueError("Duplicate run or mixed study")
            done.add(order)
            study = identity(record)
        except (ValueError, KeyError, TypeError, OverflowError) as error:
            errors.append(f"Line {line_no}. {error}")
    if errors:
        raise ValueError(f"{path} has {len(done)} of {len(trials)} valid runs. " + "\n".join(errors))
    return done, study


def run_study(args, tasks, trials, path, study):
    binary = os.environ.get("CRAPY") or str(ROOT / "target/debug/crapy")
    crapy = str(Path(shutil.which(binary) or binary).resolve())
    version = subprocess.check_output([crapy, "--version"], text=True).strip()
    info = {"agent": args.agent, "model": args.model, "crapy_version": version}
    if study and study != identity(info):
        raise ValueError("Resume with the same agent, model and CRAPy version")
    args.out.mkdir(parents=True, exist_ok=True)
    separator = "\n" if study and not path.read_bytes().endswith(b"\n") else ""
    with path.open("a") as records:
        for trial in trials:
            task = tasks[trial["task"]]
            with trial_repo(args.out, trial) as work:
                record = info | execute(args, trial, task, crapy, work)
            validate(record, trial | metadata(task))
            print(separator + json.dumps(record), file=records, flush=True)
            separator = ""


def main():
    tasks = load_tasks()
    trials = plan(tasks)
    parser = argparse.ArgumentParser(description="Run the E1 agent comparison")
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("plan")
    run = commands.add_parser("run")
    run.add_argument("--out", required=True, type=Path)
    run.add_argument("--agent", choices=("claude", "fake"), default="claude")
    run.add_argument("--model", default="claude-sonnet-5-5")
    run.add_argument("--budget-usd", default="2")
    run.add_argument("--only", choices=sorted(tasks))
    commands.add_parser("check").add_argument("out", type=Path)
    args = parser.parse_args()
    if args.command == "plan":
        print(json.dumps(trials, indent=2))
        return 0
    args.out = args.out.resolve()
    path = args.out / "records.jsonl"
    done, study = read_records(path, trials, tasks)
    if args.command == "check":
        print(f"{len(done)} of {len(trials)} valid runs")
        return int(len(done) != len(trials))
    remaining = [t for t in trials if t["order"] not in done and args.only in (None, t["task"])]
    run_study(args, tasks, remaining, path, study)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        sys.exit(str(error))

# Purpose: Run four E8 arms and save each trial's transcript and final code.
# Invariants: Each trial starts from the original task. Only check output or one prompt sentence varies by arm.
# Verify: python3 -m unittest discover -s benchmark -p test_feedback.py

import argparse
import hashlib
import json
import os
import shlex
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import agents

ARMS = ("none", "sentence", "crapy", "hints")
INSTRUCTIONS = "Run `./check` before you start and again before you finish, and fix what it reports."
SENTENCE = "Leave the code you touch easy to maintain."
GENERATED = (".git", ".e1", ".claude", "target", "node_modules", "__pycache__", ".pytest_cache")
TESTS = ("test_*.py", "*.test.ts", "tests")

# Run the task command inside Claude's sandbox. Only the runner knows which lines to send.
CHECK = """#!/usr/bin/env python3
import json
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

root = Path(__file__).resolve().parent
with tempfile.NamedTemporaryFile(dir=root / ".e1", prefix="request-") as request:
    reply = root.parent / "replies" / Path(request.name).name
    deadline = time.monotonic() + 90
    while not reply.exists():
        if time.monotonic() >= deadline:
            sys.exit("Check timed out")
        time.sleep(0.02)
    analysis_status, messages = json.loads(reply.read_text())
for message in messages:
    print(message, flush=True)
with tempfile.TemporaryDirectory() as temp:
    ignore = shutil.ignore_patterns(*{ignore!r})
    shutil.copytree(root, temp, dirs_exist_ok=True, symlinks=True, ignore=ignore)
    shutil.copytree(root.parent / "public", temp, dirs_exist_ok=True)
    status = subprocess.call({command!r}, cwd=temp)
sys.exit(1 if status or analysis_status else 0)
"""


def read_tasks(directory):
    tasks = {}
    for path in sorted(directory.glob("*/task.json")):
        task = json.loads(path.read_text())
        name = task["id"]
        if not name or Path(name).name != name or name in tasks:
            raise ValueError(f"Invalid or duplicate task id in {path}")
        repo = path.parent / "repo"
        source = (repo / task["file"]).resolve()
        if not source.is_file() or not source.is_relative_to(repo):
            raise ValueError(f"Invalid target file in {path}")
        if (repo / "check").exists():
            raise ValueError(f"{name} already contains ./check")
        if not (path.parent / "hidden").is_dir():
            raise ValueError(f"Missing hidden tests for {name}")
        filename = str(source.relative_to(repo))
        prompt = f"`{filename}`\n\n{task['request']}\n\n{INSTRUCTIONS}"
        tasks[name] = task | {"dir": path.parent, "file": filename, "prompt": prompt}
    if not tasks:
        raise ValueError(f"No tasks in {directory}")
    return tasks


def prompt_for(task, arm):
    prompt = task["prompt"]
    return f"{prompt} {SENTENCE}" if arm == "sentence" else prompt


def plan(tasks, repeats):
    order = 0
    for repeat in range(1, repeats + 1):
        for index, name in enumerate(sorted(tasks)):
            offset = (index + repeat - 1) % len(ARMS)
            for arm in ARMS[offset:] + ARMS[:offset]:
                order += 1
                digest = hashlib.sha256(prompt_for(tasks[name], arm).encode()).hexdigest()
                yield {"order": order, "task": name, "repeat": repeat, "arm": arm, "prompt_sha256": digest}


def scan_task_file(work, binary, filename, *options):
    target = work / filename
    if not target.is_file() or not target.resolve().is_relative_to(work):
        return None
    return subprocess.run(
        [binary, *options, "--", filename], cwd=work, capture_output=True, text=True, timeout=60,
    )


def measures(work, binary, filename, stage):
    run = scan_task_file(work, binary, filename, "--json", "--functions")
    functions = []
    if run and run.returncode in (0, 1):
        functions = [fn for file in json.loads(run.stdout)["files"] for fn in file["functions"]]
    return {
        f"cognitive_{stage}": max((fn["cognitive"] for fn in functions), default=None),
        f"functions_{stage}": len(functions),
    }


def findings(work, binary, filename, arm):
    if arm in ("none", "sentence"):
        return 0, []
    options = ("--config", work.parent / "policy.toml") if arm == "hints" else ()
    run = scan_task_file(work, binary, filename, *options)
    if not run:
        return 1, [f"Cannot read {filename}"]
    lines = run.stdout.splitlines()
    prefixes = (f"{filename}:", f"Warning  {filename}:", "Unverified  ")
    start = next((i for i, line in enumerate(lines) if line.startswith(prefixes)), len(lines))
    messages = lines[start:]
    if run.returncode and not messages:
        messages = [f"Cannot analyze {filename}"]
    return run.returncode, messages


def checks(work, binary, filename, arm, stop):
    counts = {"check_calls": 0, "hints_shown": 0}
    replies = work.parent / "replies"
    while not stop.wait(0.05):
        for request in (work / ".e1").glob("request-*"):
            reply = replies / request.name
            if reply.exists():
                continue
            counts["check_calls"] += 1
            status, messages = findings(work, binary, filename, arm)
            pending = replies / "pending"
            pending.write_text(json.dumps([status, messages]))
            pending.replace(reply)
            counts["hints_shown"] += any(line.startswith("  Extract lines ") for line in messages)
    return counts


def install_check(work, task):
    (work / ".e1").mkdir()
    (work.parent / "replies").mkdir()
    public = work.parent / "public"
    public.mkdir()
    base = task["dir"] / "repo"
    for pattern in TESTS:
        for source in base.glob(pattern):
            copy = shutil.copytree if source.is_dir() else shutil.copyfile
            copy(source, public / source.name)
    with (work / ".git/info/exclude").open("a") as exclude:
        exclude.write("\n/check\n")
    script = work / "check"
    script.write_text(CHECK.format(ignore=(*GENERATED, *TESTS, "check"), command=shlex.split(task["test"])))
    script.chmod(0o755)


def configure(work, args):
    root = work.parent
    settings = root / "settings.json"
    policy = root / "policy.toml"
    policy.write_text("hints = true\n")
    files = (settings, args.crapy, policy)
    private = [str(path) for path in (args.tasks, args.out, *files)]
    deny = [f"Read(/{path}/**)" for path in (args.tasks, args.out)]
    deny.extend(f"Read(/{path})" for path in files)
    settings.write_text(json.dumps({
        "sandbox": {
            "enabled": True, "autoAllowBashIfSandboxed": True, "allowUnsandboxedCommands": False,
            "filesystem": {"denyRead": private},
        },
        "permissions": {"deny": deny},
    }))
    (root / ".e1").mkdir()
    paths = [p for p in agents.agent_paths(root) if not any(path in p for path in private)]
    env = {k: v for k, v in agents.trial_env().items() if not any(path in v for path in private)}
    return dict(env, PWD=str(work), PATH=os.pathsep.join(paths), SHELL="/bin/bash")


def invoke(work, task, args, arm, transcript):
    env = configure(work, args)
    command = [
        shutil.which("claude") or "claude", "-p", prompt_for(task, arm), "--setting-sources", "project",
        "--settings", "../settings.json", "--disable-slash-commands", "--strict-mcp-config",
        "--no-session-persistence", "--permission-mode", "acceptEdits", "--output-format", "stream-json",
        "--verbose", "--disallowedTools", "Task Agent WebFetch WebSearch Monitor",
        "--model", args.model, "--max-budget-usd", "1",
    ]
    stop = threading.Event()
    with ThreadPoolExecutor(max_workers=1) as pool:
        counts = pool.submit(checks, work, args.crapy, task["file"], arm, stop)
        try:
            usage = run_agent(work, command, env, transcript)
        finally:
            stop.set()
        return usage | counts.result()


def run_agent(work, command, env, transcript):
    with transcript.open("wb") as output, transcript.open("rb") as stream:
        start = time.monotonic()
        process = subprocess.Popen(
            command, cwd=work, env=env, stdin=subprocess.DEVNULL, stdout=output,
            stderr=subprocess.DEVNULL, start_new_session=True,
        )
        result, finished = agents.stream_metrics(process, stream, timeout=900)
    return result | {"elapsed_seconds": finished - start}


def hidden_pass(work, task):
    with tempfile.TemporaryDirectory() as temp:
        ignore = shutil.ignore_patterns(*GENERATED, *TESTS)
        shutil.copytree(work, temp, dirs_exist_ok=True, symlinks=True, ignore=ignore)
        shutil.copytree(task["dir"] / "hidden", temp, dirs_exist_ok=True)
        return agents.run_tests(temp, task["test"])


def changed_files(work, base):
    tracked = agents.git(work, "diff", "--name-only", "--no-renames", "-z", base, "--")
    added = agents.git(work, "ls-files", "--others", "--exclude-standard", "-z")
    names = {os.fsdecode(name) for name in (tracked + added).split(b"\0") if name}
    return sorted(name for name in names if name != "check" and not set(Path(name).parts).intersection(GENERATED))


def execute(args, task, trial):
    name = "{task}-{repeat}-{arm}".format(**trial)
    destination = args.out / "final" / name
    transcript = args.out / "streams" / f"{name}.jsonl"
    with tempfile.TemporaryDirectory(prefix="trial-") as temp:
        work = Path(temp).resolve() / "repo"
        agents.checkout(work, task)
        base = agents.git(work, "rev-parse", "HEAD").decode().strip()
        before = measures(work, args.crapy, task["file"], "before")
        install_check(work, task)
        usage = invoke(work, task, args, trial["arm"], transcript)
        (work / "check").unlink(missing_ok=True)
        after = measures(work, args.crapy, task["file"], "after")
        if destination.exists():
            shutil.rmtree(destination)
        shutil.copytree(work, destination, symlinks=True, ignore=shutil.ignore_patterns(*GENERATED))
        return trial | usage | before | after | {
            "tests_pass": agents.tests_pass(work, task),
            "hidden_pass": hidden_pass(work, task),
            "changed_files": changed_files(work, base),
        }


def resume(path, trials):
    done = 0
    with path.open("a+b") as records:
        records.seek(0)
        for line in records:
            try:
                record = json.loads(line)
            except ValueError:
                if line.endswith(b"\n"):
                    raise
                records.truncate(records.tell() - len(line))
                break
            if done >= len(trials) or not trials[done].items() <= record.items():
                raise ValueError(f"Study differs at trial {done + 1}")
            done += 1
            if not line.endswith(b"\n"):
                records.write(b"\n")
    return trials[done:]


def main():
    parser = argparse.ArgumentParser(description="Run the E8 feedback study")
    parser.add_argument("--tasks", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--crapy", default=os.environ.get("CRAPY") or agents.ROOT / "target/debug/crapy")
    parser.add_argument("--model", default="claude-sonnet-5-6")
    parser.add_argument("--repeats", type=int, default=2)
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error("--repeats must be positive")
    args.tasks = args.tasks.resolve()
    args.out = args.out.resolve()
    args.crapy = Path(shutil.which(args.crapy) or args.crapy).resolve()
    version = subprocess.check_output([args.crapy, "--version"], text=True).strip()
    tasks = read_tasks(args.tasks)
    study = {"model": args.model, "crapy_version": version}
    trials = [trial | study for trial in plan(tasks, args.repeats)]
    (args.out / "streams").mkdir(parents=True, exist_ok=True)
    path = args.out / "records.jsonl"
    pending = resume(path, trials)
    with path.open("a") as records:
        for trial in pending:
            result = execute(args, tasks[trial["task"]], trial)
            print(json.dumps(result), file=records, flush=True)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        sys.exit(str(error))

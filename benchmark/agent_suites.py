# Purpose: Load E1 and E1b tasks and define their scoring and hook settings.
# Invariants: Each target function must survive. Feature tasks have no targets.
# Verify: CRAPY="$PWD/target/debug/crapy" python3 -I benchmark/test_agents_e1b.py -v

import hashlib
import json
import os
import shlex
import shutil
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
CONFIG = HERE.parent / "examples/strict.toml"
TASK_DIRS = {"e1": HERE / "agent-tasks", "e1b": HERE / "agent-tasks-e1b"}


def read_tasks(suite):
    tasks = {}
    for path in TASK_DIRS[suite].glob("*/task.json"):
        task = json.loads(path.read_text())
        if suite == "e1":
            task["targets"] = [{"function": task["function"], "rule": task["rule"]}]
        tasks[task["id"]] = task | {"dir": path.parent, "suite": suite}
    if len(tasks) != 15:
        raise ValueError(f"{suite.upper()} requires 15 distinct tasks")
    return tasks


def record_fields(task):
    fields = {"language": task["language"], "prompt_sha256": hashlib.sha256(task["prompt"].encode()).hexdigest()}
    if task["suite"] == "e1b":
        fields.update(suite=task["suite"], kind=task["kind"])
        if task["kind"] == "feature":
            fields["target_cleared"] = True
    return fields


def hook_command(suite, crapy, work):
    env = [f"CRAPY={crapy}", f"E1_HOOK_LOG={work / '.e1/hook.jsonl'}"]
    if suite == "e1b":
        env.append("E1_HOOK_REMAINING=1")
    return shlex.join(["env", *env, str(HERE / "agent-hook.sh")])


def fake_edit(task, work):
    overlay = os.environ.get("E1_FAKE", "solution")
    if overlay == "idle":
        return
    if overlay not in ("solution", "mutant", "naive") or not (task["dir"] / overlay).is_dir():
        raise ValueError(f"Unknown E1_FAKE value {overlay!r} for {task['id']}")
    shutil.copytree(task["dir"] / overlay, work, dirs_exist_ok=True)


def crapy_command(crapy):
    return [crapy, "--config", str(CONFIG)]


def crapy_report(work, crapy, *args):
    command = [*crapy_command(crapy), *args, "--json"]
    run = subprocess.run(command, cwd=work, capture_output=True, timeout=60)
    report = json.loads(run.stdout)
    if run.returncode not in (0, 1) or report["verdict"] == "unverified":
        raise ValueError(f"CRAPy could not verify {work}. {report.get('errors')}")
    return report


def targets_cleared(work, crapy, task):
    targets = {(t["function"], t["rule"]) for t in task["targets"]}
    if not targets:
        return True
    if not (work / task["file"]).is_file():
        return False
    report = crapy_report(work, crapy, task["file"], "--functions")
    names = {fn["name"] for file in report["files"] for fn in file.get("functions", [])}
    findings = {(f["function"], f["metric"]) for f in report["findings"]}
    return all(name in names for name, _ in targets) and targets.isdisjoint(findings)

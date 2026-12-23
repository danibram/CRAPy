# Purpose: Proof of the E1b runner: the same 45-run protocol as E1 over benchmark/agent-tasks-e1b, scoring
#   debt tasks by the findings they clear and feature tasks by the findings they must not add.
# Invariants: Uses only the standard library and the fake agent; never calls a real model. E1 stays as it was:
#   without --suite the runner plans and scores the E1 tasks.
# Verify: CRAPY=target/debug/crapy python3 -I benchmark/test_agents_e1b.py -v
"""Check the E1b suite of the agent runner with the fake agent."""

import json
import os
import subprocess
import tempfile
import unittest
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
RUNNER = ROOT / "benchmark" / "agents.py"
TASKS = ROOT / "benchmark" / "agent-tasks-e1b"
CRAPY = os.environ.get("CRAPY") or str(ROOT / "target" / "debug" / "crapy")
MODES = {"mcp", "skill", "hook"}
FIELDS = {
    "order", "task", "language", "mode", "position", "agent", "model", "crapy_version", "prompt_sha256",
    "setup_seconds", "elapsed_seconds", "tokens", "usd", "turns", "exit_code", "is_error", "permission_denials",
    "tests_pass", "target_cleared", "new_findings", "missed_edits", "changed_files", "solved", "started_at",
    "hook_calls", "hook_seconds", "tool_calls", "suite", "kind",
}


def runner(*args, env=None):
    full = dict(os.environ, CRAPY=CRAPY, **(env or {}))
    return subprocess.run(["python3", "-I", str(RUNNER), *args], cwd=ROOT, env=full, capture_output=True, text=True,
                          timeout=3600)


def plan(*extra):
    run = runner("plan", *extra)
    assert run.returncode == 0, run.stderr
    return json.loads(run.stdout)


def records(out):
    return [json.loads(line) for line in (Path(out) / "records.jsonl").read_text().splitlines() if line.strip()]


def task(kind, language):
    found = sorted(d.name for d in TASKS.iterdir() if d.is_dir()
                   and json.loads((d / "task.json").read_text())["kind"] == kind
                   and json.loads((d / "task.json").read_text())["language"] == language)
    return found[0]


def fake(out, name, overlay):
    run = runner("run", "--suite", "e1b", "--agent", "fake", "--out", out, "--only", name, env={"E1_FAKE": overlay})
    assert run.returncode == 0, run.stdout[-2000:] + run.stderr[-2000:]
    return records(out)


class Plan(unittest.TestCase):
    def test_e1b_plans_fortyfive_rotated_runs_over_its_own_tasks(self):
        entries = plan("--suite", "e1b")
        names = {d.name for d in TASKS.iterdir() if d.is_dir()}
        self.assertEqual(len(entries), 45)
        self.assertEqual({e["task"] for e in entries}, names)
        self.assertEqual(Counter((e["mode"], e["position"]) for e in entries), {(m, p): 5 for m in MODES for p in range(3)})

    def test_without_suite_the_plan_is_still_e1(self):
        self.assertEqual(plan(), plan("--suite", "e1"))
        self.assertFalse({e["task"] for e in plan()} & {d.name for d in TASKS.iterdir() if d.is_dir()})


class Scoring(unittest.TestCase):
    def test_a_debt_solution_is_solved_with_every_field(self):
        for record in fake(tempfile.mkdtemp(prefix="e1b-debt-"), task("debt", "python"), "solution"):
            self.assertEqual(set(record), FIELDS)
            self.assertEqual((record["suite"], record["kind"]), ("e1b", "debt"))
            self.assertTrue(record["solved"] and record["tests_pass"] and record["target_cleared"], record)

    def test_a_debt_mutant_is_not_solved(self):
        for record in fake(tempfile.mkdtemp(prefix="e1b-mutant-"), task("debt", "rust"), "mutant"):
            self.assertTrue(record["target_cleared"], record)
            self.assertFalse(record["tests_pass"] or record["solved"], record)

    def test_a_feature_solution_is_solved(self):
        for record in fake(tempfile.mkdtemp(prefix="e1b-feature-"), task("feature", "typescript"), "solution"):
            self.assertEqual(record["kind"], "feature")
            self.assertTrue(record["solved"] and record["tests_pass"] and record["target_cleared"], record)
            self.assertEqual(record["new_findings"], [])

    def test_a_plain_feature_passes_its_tests_but_is_not_solved(self):
        for record in fake(tempfile.mkdtemp(prefix="e1b-naive-"), task("feature", "python"), "naive"):
            self.assertTrue(record["tests_pass"], record)
            self.assertTrue(record["new_findings"], record)
            self.assertFalse(record["solved"], record)

    def test_an_idle_agent_solves_nothing(self):
        for name in (task("debt", "typescript"), task("feature", "rust")):
            for record in fake(tempfile.mkdtemp(prefix="e1b-idle-"), name, "idle"):
                self.assertFalse(record["solved"], record)
                self.assertEqual(record["changed_files"], [])


class Setup(unittest.TestCase):
    def test_hook_mode_asks_for_remaining_findings_and_answers_stay_out_of_reach(self):
        out = tempfile.mkdtemp(prefix="e1b-setup-")
        for record in fake(out, task("debt", "typescript"), "solution"):
            settings = Path(out) / "work" / f"{record['order']:02d}-{record['task']}-{record['mode']}" / ".claude" / "settings.json"
            data = json.loads(settings.read_text()) if settings.exists() else {}
            deny = data.get("sandbox", {}).get("filesystem", {}).get("denyRead", [])
            with self.subTest(mode=record["mode"]):
                if settings.exists():
                    self.assertIn(str(TASKS), deny, "the agent cannot read the reference solutions")
                if record["mode"] == "hook":
                    (entry,) = data["hooks"]["PostToolUse"]
                    self.assertIn("E1_HOOK_REMAINING=1", entry["hooks"][0]["command"])

    def test_e1_hook_mode_does_not_ask_for_remaining_findings(self):
        out = tempfile.mkdtemp(prefix="e1-setup-")
        e1 = sorted({e["task"] for e in plan()})[0]
        run = runner("run", "--agent", "fake", "--out", out, "--only", e1)
        self.assertEqual(run.returncode, 0, run.stderr)
        for record in records(out):
            if record["mode"] == "hook":
                settings = Path(out) / "work" / f"{record['order']:02d}-{record['task']}-hook" / ".claude" / "settings.json"
                self.assertNotIn("E1_HOOK_REMAINING", settings.read_text())


class Check(unittest.TestCase):
    def test_check_accepts_the_full_e1b_study_and_rejects_a_missing_run(self):
        out = tempfile.mkdtemp(prefix="e1b-full-")
        run = runner("run", "--suite", "e1b", "--agent", "fake", "--out", out)
        self.assertEqual(run.returncode, 0, run.stdout[-2000:] + run.stderr[-2000:])
        self.assertEqual(len(records(out)), 45)
        self.assertTrue(all(r["solved"] for r in records(out)))
        self.assertEqual(runner("check", "--suite", "e1b", out).returncode, 0)
        path = Path(out) / "records.jsonl"
        path.write_text("\n".join(path.read_text().splitlines()[:-1]) + "\n")
        bad = runner("check", "--suite", "e1b", out)
        self.assertNotEqual(bad.returncode, 0)
        self.assertIn("44", bad.stdout + bad.stderr)


if __name__ == "__main__":
    unittest.main()

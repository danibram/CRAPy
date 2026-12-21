# Purpose: Proof of the E1 runner: a balanced plan of 45 runs, one isolated repository per run set up for
#   its mode, the same prompt in every mode, and a record per run that scores it from the files alone.
# Invariants: Uses only the standard library, the CRAPy binary from $CRAPY or target/debug/crapy and the
#   runner's offline `fake` agent. No network, no real agent and nothing written under benchmark/.
# Verify: python3 -I benchmark/test_agents.py -v
"""Exercise benchmark/agents.py through its command line with the offline fake agent."""

import importlib.util
import json
import os
import signal
import subprocess
import tempfile
import unittest
from collections import Counter
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
RUNNER = ROOT / "benchmark" / "agents.py"
CRAPY = os.environ.get("CRAPY") or str(ROOT / "target" / "debug" / "crapy")
MODES = {"mcp", "skill", "hook"}
FIELDS = {
    "order", "task", "language", "mode", "position", "agent", "model", "crapy_version", "prompt_sha256",
    "setup_seconds", "elapsed_seconds", "tokens", "usd", "turns", "exit_code", "is_error", "permission_denials",
    "tests_pass", "target_cleared", "new_findings", "missed_edits", "changed_files", "solved", "started_at",
    "hook_calls", "hook_seconds", "tool_calls",
}
TOKENS = {"input", "output", "cache_read", "cache_write"}


def runner(*args, env=None):
    full = dict(os.environ, CRAPY=CRAPY, **(env or {}))
    return subprocess.run(["python3", "-I", str(RUNNER), *args], cwd=ROOT, env=full, capture_output=True, text=True,
                          timeout=3600)


def plan():
    run = runner("plan")
    assert run.returncode == 0, run.stderr
    return json.loads(run.stdout)


def records(out):
    path = Path(out) / "records.jsonl"
    return [json.loads(line) for line in path.read_text().splitlines() if line.strip()]


def first(language):
    return next(entry["task"] for entry in plan() if entry["task"].startswith({"typescript": "ts", "python": "py", "rust": "rs"}[language]))


class Plan(unittest.TestCase):
    def test_fortyfive_runs_with_every_mode_once_per_task_and_balanced_positions(self):
        entries = plan()
        self.assertEqual(len(entries), 45)
        self.assertEqual([e["order"] for e in entries], list(range(1, 46)))
        by_task = Counter(e["task"] for e in entries)
        self.assertEqual(set(by_task.values()), {3})
        for task in by_task:
            self.assertEqual({e["mode"] for e in entries if e["task"] == task}, MODES)
        self.assertEqual(Counter((e["mode"], e["position"]) for e in entries), {(m, p): 5 for m in MODES for p in range(3)})


class FakeRuns(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.out = tempfile.mkdtemp(prefix="e1-runs-")
        cls.task = first("typescript")
        run = runner("run", "--agent", "fake", "--out", cls.out, "--only", cls.task)
        assert run.returncode == 0, run.stdout + run.stderr

    def test_one_record_per_mode_with_every_field(self):
        got = records(self.out)
        self.assertEqual(sorted(r["mode"] for r in got), sorted(MODES))
        for record in got:
            self.assertEqual(set(record), FIELDS)
            self.assertEqual(set(record["tokens"]), TOKENS)
            self.assertEqual(record["agent"], "fake")
            self.assertTrue(record["solved"] and record["tests_pass"] and record["target_cleared"], record)
            self.assertEqual((record["new_findings"], record["missed_edits"]), ([], 0))
            self.assertGreaterEqual(record["setup_seconds"], 0)
            self.assertTrue(record["changed_files"], "the fake agent changed the target file")

    def test_every_mode_gets_the_same_prompt(self):
        self.assertEqual(len({r["prompt_sha256"] for r in records(self.out)}), 1)

    def test_each_mode_is_set_up_and_the_others_are_not(self):
        for record in records(self.out):
            work = Path(self.out) / "work" / f"{record['order']:02d}-{record['task']}-{record['mode']}"
            mcp = work / ".e1" / "mcp.json"
            skill = work / ".claude" / "skills" / "crapy" / "SKILL.md"
            settings = work / ".claude" / "settings.json"
            hooks = json.loads(settings.read_text()).get("hooks", {}) if settings.exists() else {}
            with self.subTest(mode=record["mode"]):
                self.assertEqual(mcp.exists(), record["mode"] == "mcp")
                self.assertEqual(skill.exists(), record["mode"] == "skill")
                self.assertEqual("PostToolUse" in hooks, record["mode"] == "hook")
                if record["mode"] == "mcp":
                    server = json.loads(mcp.read_text())["mcpServers"]["crapy"]
                    self.assertEqual(server["args"], ["mcp"])
                if record["mode"] == "skill":
                    self.assertEqual(skill.read_text(), (ROOT / "examples" / "agents" / "SKILL.md").read_text())
                if record["mode"] == "hook":
                    (entry,) = hooks["PostToolUse"]
                    self.assertIn("Edit", entry["matcher"])
                    self.assertIn("Write", entry["matcher"])
                    self.assertIn("Bash", entry["matcher"])
                    self.assertIn("agent-hook.sh", entry["hooks"][0]["command"])

    def test_the_mode_files_are_not_counted_as_changes(self):
        for record in records(self.out):
            self.assertFalse(any(p.startswith((".e1", ".claude")) for p in record["changed_files"]), record["changed_files"])

    def test_a_second_run_resumes_without_duplicates(self):
        run = runner("run", "--agent", "fake", "--out", self.out, "--only", self.task)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(len(records(self.out)), 3)


class Scoring(unittest.TestCase):
    def test_a_mutant_is_not_solved_although_the_finding_is_gone(self):
        out = tempfile.mkdtemp(prefix="e1-mutant-")
        run = runner("run", "--agent", "fake", "--out", out, "--only", first("python"), env={"E1_FAKE": "mutant"})
        self.assertEqual(run.returncode, 0, run.stderr)
        for record in records(out):
            self.assertTrue(record["target_cleared"], record)
            self.assertFalse(record["tests_pass"], record)
            self.assertFalse(record["solved"], record)

    def test_an_agent_that_does_nothing_is_not_solved(self):
        out = tempfile.mkdtemp(prefix="e1-idle-")
        run = runner("run", "--agent", "fake", "--out", out, "--only", first("rust"), env={"E1_FAKE": "idle"})
        self.assertEqual(run.returncode, 0, run.stderr)
        for record in records(out):
            self.assertTrue(record["tests_pass"], record)
            self.assertFalse(record["target_cleared"], record)
            self.assertFalse(record["solved"], record)
            self.assertEqual(record["changed_files"], [])


class Stop(unittest.TestCase):
    def test_a_group_left_with_only_zombies_counts_as_stopped(self):
        # On macOS, killpg on a process group whose members are all zombies fails with EPERM.
        spec = importlib.util.spec_from_file_location("agents", RUNNER)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        sent = []

        def killpg(pid, sig):
            sent.append(sig)
            if sig == 0:
                raise PermissionError(1, "Operation not permitted")

        class Finished:
            pid = 999_999
            returncode = 0

            def poll(self):
                return 0

            def wait(self, timeout=None):
                return 0

        with mock.patch.object(module.os, "killpg", killpg):
            module.stop_group(Finished())
        self.assertEqual(sent[0], signal.SIGTERM)
        self.assertNotIn(signal.SIGKILL, sent)


class Check(unittest.TestCase):
    def test_check_accepts_the_full_study_and_rejects_a_missing_run(self):
        out = tempfile.mkdtemp(prefix="e1-full-")
        run = runner("run", "--agent", "fake", "--out", out)
        self.assertEqual(run.returncode, 0, run.stdout[-2000:] + run.stderr[-2000:])
        self.assertEqual(len(records(out)), 45)
        self.assertEqual(runner("check", out).returncode, 0)
        path = Path(out) / "records.jsonl"
        lines = path.read_text().splitlines()
        path.write_text("\n".join(lines[:-1]) + "\n")
        bad = runner("check", out)
        self.assertNotEqual(bad.returncode, 0)
        self.assertIn("44", bad.stdout + bad.stderr)


if __name__ == "__main__":
    unittest.main()

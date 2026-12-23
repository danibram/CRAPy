# Purpose: Proof of the E1 task set: 15 small repositories, five per language, each with one CRAPy finding
#   to clear, a reference solution that clears it and a mutant that clears it but breaks behaviour.
# Invariants: Uses only the standard library and the CRAPy binary from $CRAPY or target/debug/crapy.
#   Every task runs in a fresh temporary Git repository; nothing is written under benchmark/.
# Verify: python3 -I -m unittest benchmark/test_agent_tasks.py -v
"""Validate the E1 task fixtures before any agent runs them."""

import json
import os
import shutil
import subprocess
import tempfile
import unittest
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TASKS = ROOT / "benchmark" / "agent-tasks"
CRAPY = [os.environ.get("CRAPY") or ROOT / "target/debug/crapy", "--config", ROOT / "examples/strict.toml"]
LANGUAGES = {"typescript": "node --test", "python": "python3 -m unittest", "rust": "cargo test --offline --quiet"}
RULES = {"code_lines", "cognitive", "cyclomatic", "identical_branches", "max_boolean_operators", "nesting", "parameters"}
PREFIX = {"typescript": "ts-", "python": "py-", "rust": "rs-"}
KEYS = {"id", "language", "file", "function", "rule", "prompt", "test"}


def tasks():
    found = [json.loads((d / "task.json").read_text()) | {"dir": d} for d in TASKS.iterdir() if d.is_dir()]
    return sorted(found, key=lambda task: task["id"])


def git(repo, *args):
    subprocess.run(["git", "-c", "user.name=e1", "-c", "user.email=e1@example.com", "-c", "commit.gpgsign=false", *args],
                   cwd=repo, check=True, capture_output=True)


def checkout(task, overlay=None):
    """A temporary Git repository with the task's starting tree committed, plus an optional overlay."""
    tmp = Path(tempfile.mkdtemp(prefix=f"e1-{task['id']}-"))
    shutil.copytree(task["dir"] / "repo", tmp, dirs_exist_ok=True)
    git(tmp, "init", "-q", "-b", "main")
    git(tmp, "add", ".")
    git(tmp, "commit", "-qm", "base")
    if overlay:
        shutil.copytree(task["dir"] / overlay, tmp, dirs_exist_ok=True)
    return tmp


def tests_pass(task, repo):
    with tempfile.TemporaryDirectory() as target:
        env = dict(os.environ, CARGO_TARGET_DIR=target)
        run = subprocess.run(task["test"], shell=True, cwd=repo, env=env, capture_output=True, text=True, timeout=600)
    return run.returncode == 0, run.stdout + run.stderr


def findings(task, repo):
    run = subprocess.run([*CRAPY, task["file"], "--json"], cwd=repo, capture_output=True, text=True)
    report = json.loads(run.stdout)
    return [(f["function"], f["metric"]) for f in report["findings"]], report


def functions(repo, path):
    run = subprocess.run([*CRAPY, path, "--json", "--functions"], cwd=repo, capture_output=True, text=True)
    report = json.loads(run.stdout)
    return {f["name"] for file in report["files"] for f in file.get("functions", [])}


class TaskSet(unittest.TestCase):
    def test_fifteen_tasks_five_per_language_with_varied_rules(self):
        all_tasks = tasks()
        self.assertEqual(len(all_tasks), 15)
        self.assertEqual(Counter(t["language"] for t in all_tasks), {lang: 5 for lang in LANGUAGES})
        self.assertEqual(len({t["id"] for t in all_tasks}), 15)
        self.assertGreaterEqual(len({t["rule"] for t in all_tasks}), 5, "the set covers at least five rules")
        for lang in LANGUAGES:
            rules = {t["rule"] for t in all_tasks if t["language"] == lang}
            self.assertGreaterEqual(len(rules), 3, f"{lang} covers at least three rules")

    def test_each_task_is_complete_and_small(self):
        for task in tasks():
            with self.subTest(task=task["id"]):
                self.assertEqual(set(task) - {"dir"}, KEYS)
                self.assertEqual(task["test"], LANGUAGES[task["language"]])
                self.assertTrue(task["id"].startswith(PREFIX[task["language"]]), task["id"])
                self.assertIn(task["rule"], RULES)
                self.assertIn(task["file"], task["prompt"])
                self.assertIn(task["function"], task["prompt"])
                for side in ("repo", "solution", "mutant"):
                    self.assertTrue((task["dir"] / side / task["file"]).is_file(), f"{side}/{task['file']}")
                lines = sum(len(p.read_text().splitlines()) for p in (task["dir"] / "repo").rglob("*") if p.is_file())
                self.assertLessEqual(lines, 250, "a task repository stays small")
                self.assertFalse(any(p.name in {"node_modules", "target", "__pycache__"} for p in task["dir"].rglob("*")))


class Base(unittest.TestCase):
    def test_the_base_passes_its_tests_and_has_exactly_the_target_finding(self):
        for task in tasks():
            with self.subTest(task=task["id"]):
                repo = checkout(task)
                ok, output = tests_pass(task, repo)
                self.assertTrue(ok, output[-2000:])
                found, _ = findings(task, repo)
                self.assertIn((task["function"], task["rule"]), found)
                self.assertEqual([f for f in found if f[0] == task["function"]], [(task["function"], task["rule"])],
                                 "the target function has only the target finding")


class Solutions(unittest.TestCase):
    def test_the_reference_solution_clears_the_finding_keeps_tests_and_adds_nothing(self):
        for task in tasks():
            with self.subTest(task=task["id"]):
                repo = checkout(task, "solution")
                ok, output = tests_pass(task, repo)
                self.assertTrue(ok, output[-2000:])
                found, _ = findings(task, repo)
                self.assertNotIn((task["function"], task["rule"]), found)
                self.assertIn(task["function"], functions(repo, task["file"]), "the target function still exists")
                ratchet = subprocess.run([*CRAPY, ".", "--diff=HEAD", "--ratchet"], cwd=repo, capture_output=True, text=True)
                self.assertEqual(ratchet.returncode, 0, ratchet.stdout[-2000:])

    def test_the_mutant_clears_the_finding_but_the_tests_catch_it(self):
        for task in tasks():
            with self.subTest(task=task["id"]):
                repo = checkout(task, "mutant")
                found, _ = findings(task, repo)
                self.assertNotIn((task["function"], task["rule"]), found, "the mutant also clears the finding")
                ok, _ = tests_pass(task, repo)
                self.assertFalse(ok, "the tests must catch a refactor that changes behaviour")


if __name__ == "__main__":
    unittest.main()

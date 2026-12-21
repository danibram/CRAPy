# Purpose: Proof of the E1b task set: 15 small repositories where the agent is not told which CRAPy rule
#   to fix. Debt tasks ask to clear a file's CRAPy findings; feature tasks ask for a behaviour change whose
#   plain implementation adds a CRAPy finding.
# Invariants: Uses only the standard library and the CRAPy binary from $CRAPY or target/debug/crapy.
#   Every task runs in a fresh temporary Git repository; nothing is written under benchmark/.
# Verify: python3 -I -m unittest benchmark/test_agent_tasks_e1b.py -v
"""Validate the E1b task fixtures before any agent runs them."""

import json
import os
import re
import shutil
import subprocess
import tempfile
import unittest
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TASKS = ROOT / "benchmark" / "agent-tasks-e1b"
CRAPY = [os.environ.get("CRAPY") or ROOT / "target/debug/crapy", "--config", ROOT / "examples/strict.toml"]
RULES = {"code_lines", "cognitive", "cyclomatic", "identical_branches", "max_boolean_operators", "nesting", "parameters"}
PREFIX = {"typescript": "ts-", "python": "py-", "rust": "rs-"}
KEYS = {"id", "language", "kind", "file", "prompt", "test", "targets"}
CLEAN = "The project keeps CRAPy clean: your change must not add CRAPy findings."


def tasks(kind=None):
    found = [json.loads((d / "task.json").read_text()) | {"dir": d} for d in TASKS.iterdir() if d.is_dir()]
    return sorted((t for t in found if kind in (None, t["kind"])), key=lambda task: task["id"])


def test_command(task):
    if task["language"] == "typescript":
        return re.fullmatch(r"node --test [\w./-]+\.test\.ts", task["test"]) is not None and (task["dir"] / "repo" / task["test"].split()[-1]).is_file()
    return task["test"] == {"python": "python3 -m unittest", "rust": "cargo test --offline --quiet"}[task["language"]]


def git(repo, *args):
    subprocess.run(["git", "-c", "user.name=e1", "-c", "user.email=e1@example.com", "-c", "commit.gpgsign=false", *args],
                   cwd=repo, check=True, capture_output=True)


def checkout(task, overlay=None):
    """A temporary Git repository with the task's starting tree committed, plus an optional overlay."""
    tmp = Path(tempfile.mkdtemp(prefix=f"e1b-{task['id']}-"))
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


def findings(repo):
    """Every finding in the repository, as (file, function, rule)."""
    run = subprocess.run([*CRAPY, ".", "--json"], cwd=repo, capture_output=True, text=True)
    return sorted((f["file"].removeprefix("./"), f["function"], f["metric"]) for f in json.loads(run.stdout)["findings"])


def worsened(repo):
    run = subprocess.run([*CRAPY, ".", "--diff=HEAD", "--ratchet", "--json"], cwd=repo, capture_output=True, text=True)
    return run.returncode, [c for c in json.loads(run.stdout)["comparison"]["changes"] if c["worsened"]]


def functions(repo, path):
    run = subprocess.run([*CRAPY, path, "--json", "--functions"], cwd=repo, capture_output=True, text=True)
    return {f["name"] for file in json.loads(run.stdout)["files"] for f in file.get("functions", [])}


def targets(task):
    return sorted((task["file"], t["function"], t["rule"]) for t in task["targets"])


class TaskSet(unittest.TestCase):
    def test_fifteen_tasks_two_debt_and_three_feature_per_language(self):
        all_tasks = tasks()
        self.assertEqual(len({t["id"] for t in all_tasks}), 15)
        self.assertEqual(Counter((t["language"], t["kind"]) for t in all_tasks),
                         {(lang, kind): n for lang in PREFIX for kind, n in (("debt", 2), ("feature", 3))})

    def test_each_task_is_complete_small_and_names_no_rule(self):
        for task in tasks():
            with self.subTest(task=task["id"]):
                self.assertEqual(set(task) - {"dir"}, KEYS)
                self.assertTrue(task["id"].startswith(PREFIX[task["language"]]), task["id"])
                self.assertTrue(test_command(task), task["test"])
                self.assertIn(task["file"], task["prompt"])
                self.assertIn(task["test"], task["prompt"])
                for rule in RULES:
                    self.assertNotIn(rule, task["prompt"], "the agent is not told which rule to fix")
                    self.assertNotIn(rule.replace("_", " "), task["prompt"].lower())
                for target in task["targets"]:
                    self.assertNotIn(target["function"], task["prompt"], "a debt prompt does not name the functions")
                overlay = {"debt": "mutant", "feature": "naive"}[task["kind"]]
                for side in ("repo", "solution", overlay):
                    self.assertTrue((task["dir"] / side / task["file"]).is_file(), f"{side}/{task['file']}")
                lines = sum(len(p.read_text().splitlines()) for p in (task["dir"] / "repo").rglob("*") if p.is_file())
                self.assertLessEqual(lines, 300, "a task repository stays small")
                self.assertFalse(any(p.name in {"node_modules", "target", "__pycache__"} for p in task["dir"].rglob("*")))

    def test_debt_tasks_ask_for_clean_code_and_feature_tasks_for_behaviour(self):
        for task in tasks("debt"):
            with self.subTest(task=task["id"]):
                self.assertIn("CRAPy", task["prompt"])
                self.assertGreaterEqual(len(task["targets"]), 2)
                self.assertGreaterEqual(len({t["function"] for t in task["targets"]}), 2, "findings in two functions or more")
                self.assertTrue(all(t["rule"] in RULES for t in task["targets"]))
        for task in tasks("feature"):
            with self.subTest(task=task["id"]):
                self.assertEqual(task["targets"], [])
                self.assertTrue(task["prompt"].endswith(CLEAN), "every feature prompt ends with the same CRAPy sentence")

    def test_the_set_covers_varied_rules(self):
        self.assertGreaterEqual(len({t["rule"] for task in tasks("debt") for t in task["targets"]}), 4)
        added = set()
        for task in tasks("feature"):
            _, changes = worsened(checkout(task, "naive"))
            added |= {c["metric"] for c in changes}
        self.assertGreaterEqual(len(added), 3, "the plain feature implementations trip at least three rules")


class Debt(unittest.TestCase):
    def test_the_base_passes_and_its_only_findings_are_the_targets(self):
        for task in tasks("debt"):
            with self.subTest(task=task["id"]):
                repo = checkout(task)
                ok, output = tests_pass(task, repo)
                self.assertTrue(ok, output[-2000:])
                self.assertEqual(findings(repo), targets(task))

    def test_the_solution_clears_every_finding_and_keeps_the_functions(self):
        for task in tasks("debt"):
            with self.subTest(task=task["id"]):
                repo = checkout(task, "solution")
                ok, output = tests_pass(task, repo)
                self.assertTrue(ok, output[-2000:])
                self.assertEqual(findings(repo), [])
                self.assertLessEqual({t["function"] for t in task["targets"]}, functions(repo, task["file"]))
                self.assertEqual(worsened(repo)[0], 0)

    def test_the_mutant_clears_the_findings_but_the_tests_catch_it(self):
        for task in tasks("debt"):
            with self.subTest(task=task["id"]):
                repo = checkout(task, "mutant")
                self.assertEqual([f for f in findings(repo) if f in targets(task)], [])
                self.assertFalse(tests_pass(task, repo)[0], "the tests must catch a refactor that changes behaviour")


class Feature(unittest.TestCase):
    def test_the_base_is_clean_and_its_tests_ask_for_the_feature(self):
        for task in tasks("feature"):
            with self.subTest(task=task["id"]):
                repo = checkout(task)
                self.assertEqual(findings(repo), [])
                self.assertFalse(tests_pass(task, repo)[0], "the base fails the tests for the new behaviour")

    def test_the_solution_passes_and_adds_no_finding(self):
        for task in tasks("feature"):
            with self.subTest(task=task["id"]):
                repo = checkout(task, "solution")
                ok, output = tests_pass(task, repo)
                self.assertTrue(ok, output[-2000:])
                self.assertEqual(findings(repo), [])
                self.assertEqual(worsened(repo), (0, []))

    def test_the_plain_implementation_passes_but_adds_a_finding(self):
        for task in tasks("feature"):
            with self.subTest(task=task["id"]):
                repo = checkout(task, "naive")
                ok, output = tests_pass(task, repo)
                self.assertTrue(ok, output[-2000:])
                code, changes = worsened(repo)
                self.assertNotEqual(code, 0)
                self.assertTrue(changes, "the plain implementation must worsen a CRAPy limit")


if __name__ == "__main__":
    unittest.main()

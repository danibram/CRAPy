# Purpose: Check that every E8 task can tell a careless change from a maintainable one.
# Invariants: Original tests pass before the change. Hidden tests fail before it and pass after both answers.
# Verify: python3 -m unittest discover -s benchmark -p 'test_feedback_*.py'

import json
import os
import re
import shlex
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
CRAPY = os.environ.get("CRAPY", str(HERE.parent / "target/debug/crapy"))
FIELDS = {"id", "language", "file", "function", "request", "test"}
TESTS = {"python": ("python3 -m unittest", "test_*.py"), "typescript": ("node --test", "*.test.ts")}
HINTS_AT_THE_STUDY = re.compile(r"crapy|complex|maintain|refactor|extract|helper|split|clean|nest", re.I)


def tests(folders, command):
    """Overlay the folders in order and run the tests of the last one that has any."""
    with tempfile.TemporaryDirectory() as temp:
        for folder in folders:
            shutil.copytree(folder, temp, dirs_exist_ok=True)
        run = subprocess.run(shlex.split(command), cwd=temp, capture_output=True, text=True, timeout=60)
        return run.returncode == 0


def scan(path):
    with tempfile.TemporaryDirectory() as temp:
        policy = Path(temp) / "policy.toml"
        policy.write_text("hints = true\n")
        command = [CRAPY, str(path), "--config", policy, "--json"]
        run = subprocess.run(command, capture_output=True, text=True, timeout=60)
    return json.loads(run.stdout)


def cognitive(report, name):
    return max(f["cognitive"] for file in report["files"] for f in file["functions"] if f["name"] == name)


class TaskChecks:
    folder = ""
    languages: dict = {}

    def tasks(self):
        for path in sorted((HERE / "feedback-tasks" / self.folder).glob("*/task.json")):
            with self.subTest(task=path.parent.name):
                yield path.parent, json.loads(path.read_text())

    def test_the_set_is_complete_and_the_request_gives_nothing_away(self):
        found: dict = {}
        for folder, task in self.tasks():
            found[task["language"]] = found.get(task["language"], 0) + 1
            self.assertEqual(set(task), FIELDS)
            self.assertEqual(task["id"], folder.name)
            self.assertEqual(task["test"], TESTS[task["language"]][0])
            self.assertIsNone(HINTS_AT_THE_STUDY.search(task["request"]))
            self.assertGreater(len(task["request"]), 80)
            self.assertFalse([p for p in (folder / "repo").rglob("*") if "hidden" in p.name])
        self.assertEqual(found, self.languages)

    def test_the_function_starts_over_the_limit_and_has_a_block_worth_extracting(self):
        for folder, task in self.tasks():
            report = scan(folder / "repo" / task["file"])
            self.assertTrue(22 <= cognitive(report, task["function"]) <= 35)
            self.assertEqual({f["function"] for f in report["findings"]}, {task["function"]})
            self.assertTrue(report["hints"][0]["extract"]["enough"])

    def test_the_naive_answer_works_and_makes_the_function_worse(self):
        for folder, task in self.tasks():
            before = cognitive(scan(folder / "repo" / task["file"]), task["function"])
            after = cognitive(scan(folder / "naive" / task["file"]), task["function"])
            self.assertGreaterEqual(after, before + 2)
            self.assertTrue(tests([folder / "repo", folder / "naive"], task["test"]))

    def test_the_solution_works_and_meets_the_limits(self):
        for folder, task in self.tasks():
            self.assertEqual(scan(folder / "solution" / task["file"])["findings"], [])
            self.assertTrue(tests([folder / "repo", folder / "solution"], task["test"]))

    def test_hidden_tests_fail_before_the_change_and_pass_after_it(self):
        for folder, task in self.tasks():
            hidden = [p.name for p in (folder / "hidden").glob(TESTS[task["language"]][1])]
            self.assertTrue(hidden)
            self.assertFalse({p.name for p in (folder / "repo").iterdir()} & set(hidden))
            self.assertTrue(tests([folder / "repo"], task["test"]))
            self.assertFalse(tests([folder / "repo", folder / "hidden"], task["test"]))
            for answer in ("naive", "solution"):
                self.assertTrue(tests([folder / "repo", folder / answer, folder / "hidden"], task["test"]))


class PilotTasks(TaskChecks, unittest.TestCase):
    folder = "pilot"
    languages = {"python": 2, "typescript": 1}


if __name__ == "__main__":
    unittest.main()

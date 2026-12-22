# Purpose: Test the blind comparison of the code that each E8 arm left.
# Invariants: No test calls a model. Stubs stand in for both judges and read only the prompt.
# Verify: python3 -m unittest discover -s benchmark -p test_feedback_judge.py

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
ARMS = ("none", "sentence", "crapy", "hints")
# Each stub picks the version with the lower COST. "first" always answers 1, whatever the order.
STUB = """#!%s
import json, os, re, sys
from pathlib import Path
name, prompt = Path(sys.argv[0]).name, sys.stdin.read()
with open(os.environ["STUB_LOG"], "a") as log:
    log.write(json.dumps({"judge": name, "args": sys.argv[1:], "prompt": prompt, "files": os.listdir(".")}) + "\\n")
costs = [int(n) for n in re.findall(r"COST = (\\d+)", prompt)]
if os.environ.get("STUB_MODE") == "broken" and name == "codex":
    sys.exit("no answer")
if os.environ.get("STUB_MODE") == "first" and name == "codex":
    winner = "1"
else:
    winner = "tie" if costs[0] == costs[1] else "1" if costs[0] < costs[1] else "2"
print("Thinking about {braces} first.")
print(json.dumps({"winner": winner, "reason": "lower cost"}))
""" % sys.executable


class JudgeTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.costs = {"none": 9, "sentence": 2, "crapy": 2, "hints": 1}
        self.failed = set()
        (self.root / "bin").mkdir()
        for name in ("claude", "codex"):
            stub = self.root / "bin" / name
            stub.write_text(STUB)
            stub.chmod(0o755)

    def write_study(self, repeats=2):
        records = []
        for task in ("py-a", "ts-b"):
            folder = self.root / "tasks" / task
            folder.mkdir(parents=True, exist_ok=True)
            (folder / "task.json").write_text(json.dumps({"id": task, "file": "bill.py", "request": f"Request of {task}."}))
            for repeat in range(1, repeats + 1):
                for arm in ARMS:
                    final = self.root / "out/final" / f"{task}-{repeat}-{arm}"
                    final.mkdir(parents=True, exist_ok=True)
                    (final / "bill.py").write_text(f"COST = {self.costs[arm]}\nARM = {ARMS.index(arm)}\n")
                    (final / "helper.py").write_text("HELPER = True\n")
                    (final / "test_bill.py").write_text("SECRET_TEST = 1\n")
                    ok = (task, repeat, arm) not in self.failed
                    records.append({"task": task, "repeat": repeat, "arm": arm, "tests_pass": True, "hidden_pass": ok})
        (self.root / "out/records.jsonl").write_text("".join(json.dumps(r) + "\n" for r in records))

    def judge(self, mode="", code=0):
        env = dict(os.environ, PATH=f"{self.root / 'bin'}{os.pathsep}{os.environ['PATH']}",
                   STUB_LOG=str(self.root / "stub.jsonl"), STUB_MODE=mode)
        command = [sys.executable, str(HERE / "feedback_judge.py"), "--tasks", str(self.root / "tasks"), "--out", str(self.root / "out")]
        run = subprocess.run(command, env=env, capture_output=True, text=True)
        self.assertEqual(run.returncode, code, run.stderr)
        if code:
            return None
        return json.loads((self.root / "out/summary.json").read_text())

    def calls(self):
        path = self.root / "stub.jsonl"
        return [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []

    def test_both_judges_see_each_pair_in_both_orders_without_the_arm(self):
        self.write_study()
        self.judge()
        calls = self.calls()
        # 2 tasks, 2 repeats, 4 pairs, 2 orders and 2 judges.
        self.assertEqual(len(calls), 64)
        self.assertEqual({c["judge"] for c in calls}, {"claude", "codex"})
        self.assertEqual(len({(c["judge"], c["prompt"]) for c in calls}), 32, "repeats hold the same code here")
        for call in calls:
            self.assertEqual(call["files"], [], "judges run in an empty folder")
            self.assertIn("Request of ", call["prompt"])
            self.assertEqual(call["prompt"].count("HELPER = True"), 2)
            self.assertNotIn("SECRET_TEST", call["prompt"])
            for word in ("crapy", "hints", "sentence arm", "check"):
                self.assertNotIn(word, call["prompt"].lower())
            for word in ("trivial", "tie"):
                self.assertIn(word, call["prompt"].lower())

    def test_the_summary_counts_tasks_per_pair(self):
        self.write_study()
        pairs = self.judge()["pairs"]
        self.assertEqual(list(pairs), ["hints-none", "hints-crapy", "hints-sentence", "crapy-none"])
        self.assertEqual(pairs["hints-none"] | {"tasks": None}, {"wins": 2, "losses": 0, "ties": 0, "flips": 0, "judged": 8, "agree": 4, "tasks": None})
        self.assertEqual(pairs["hints-none"]["tasks"], {"py-a": 4, "ts-b": 4})
        self.costs["hints"] = 5
        self.write_study()
        (self.root / "out/votes.jsonl").unlink()
        pairs = self.judge()["pairs"]
        self.assertEqual((pairs["hints-crapy"]["wins"], pairs["hints-crapy"]["losses"]), (0, 2))

    def test_an_answer_that_changes_with_the_order_is_a_tie(self):
        self.write_study()
        pair = self.judge("first")["pairs"]["hints-none"]
        self.assertEqual((pair["flips"], pair["judged"], pair["agree"]), (4, 8, 0))
        self.assertEqual(pair["tasks"], {"py-a": 2, "ts-b": 2}, "the other judge still counts")

    def test_failing_code_loses_without_asking_and_two_failures_tie(self):
        self.failed = {("py-a", 1, "hints"), ("py-a", 2, "hints"), ("py-a", 1, "none")}
        self.write_study()
        summary = self.judge()
        # Repeat 1 of py-a fails in both arms. In repeat 2 only hints fails, and each judge counts it.
        self.assertEqual(summary["pairs"]["hints-none"]["tasks"]["py-a"], -2)
        self.assertEqual(summary["pairs"]["hints-crapy"]["tasks"]["py-a"], -4)
        self.assertEqual(summary["passed"], {"none": 3, "sentence": 4, "crapy": 4, "hints": 2})

    def test_identical_code_ties_without_asking(self):
        self.write_study(repeats=1)
        for task in ("py-a", "ts-b"):
            source = self.root / "out/final" / f"{task}-1-crapy" / "bill.py"
            (self.root / "out/final" / f"{task}-1-hints" / "bill.py").write_text(source.read_text())
        self.assertEqual(self.judge()["pairs"]["hints-crapy"]["ties"], 2)
        self.assertEqual(len(self.calls()), 2 * 3 * 2 * 2)

    def test_it_resumes_and_a_judge_without_an_answer_stops_it(self):
        self.write_study()
        self.judge("broken", code=1)
        self.assertFalse((self.root / "out/summary.json").exists())
        self.judge()
        votes = [json.loads(line) for line in (self.root / "out/votes.jsonl").read_text().splitlines()]
        self.assertEqual(len(votes), 64)
        self.assertEqual(len({json.dumps(v["key"]) for v in votes}), 64)
        before = len(self.calls())
        self.judge()
        self.assertEqual(len(self.calls()), before)


if __name__ == "__main__":
    unittest.main()

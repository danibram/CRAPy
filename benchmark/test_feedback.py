# Purpose: Test the E8 trials that compare no CRAPy, CRAPy without hints and CRAPy with hints.
# Invariants: No test calls a model. A stub stands in for Claude and records what each arm could see.
# Verify: python3 -m unittest discover -s benchmark -p test_feedback.py

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
CRAPY = os.environ.get("CRAPY", str(HERE.parent / "target/debug/crapy"))
ARMS = ("none", "crapy", "hints")

BASE = """def bill(items, member):
    total = 0
    for item in items:
        if item["kind"] == "food":
            if item["qty"] > 10:
                if member:
                    total += item["qty"] * 8
                else:
                    total += item["qty"] * 9
            else:
                total += item["qty"] * 10
        elif item["kind"] == "book":
            if member:
                total += item["qty"] * 4
            else:
                total += item["qty"] * 5
    for item in items:
        if item["kind"] == "food" and item["qty"] > 100:
            if member:
                total -= 50
            else:
                total -= 20
    return total
"""
DONE = BASE.replace("    return total\n", "    return max(total, 1)\n")
TEST = """import unittest
from bill import bill
class T(unittest.TestCase):
    def test_one(self):
        self.assertEqual(bill([{"kind": "food", "qty": 1}], False), 10)
"""
HIDDEN = """import unittest
from bill import bill
class Hidden(unittest.TestCase):
    def test_minimum(self):
        self.assertEqual(bill([], False), 1)
"""
STUB = """#!%s
import json, os, shutil, subprocess, sys
from pathlib import Path
check = subprocess.run(["./check"], capture_output=True, text=True)
seen = sorted(str(p) for p in Path(".").rglob("*") if ".git/" not in str(p))
with open(os.environ["STUB_LOG"], "a") as log:
    log.write(json.dumps({"args": sys.argv[1:], "check": check.stdout, "code": check.returncode,
                          "files": seen, "crapy": shutil.which("crapy")}) + "\\n")
Path("bill.py").write_text(os.environ["STUB_CODE"])
Path("test_bill.py").write_text("raise SystemExit(1)")
usage = {"input_tokens": 5, "output_tokens": 7, "cache_read_input_tokens": 0, "cache_creation_input_tokens": 0}
print(json.dumps({"type": "result", "is_error": False, "num_turns": 2, "total_cost_usd": 0.5, "usage": usage}))
""" % sys.executable


class FeedbackTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        for name in ("py-a", "py-b"):
            task = self.root / "tasks" / name
            (task / "repo").mkdir(parents=True)
            (task / "hidden").mkdir()
            (task / "repo/bill.py").write_text(BASE)
            (task / "repo/test_bill.py").write_text(TEST)
            (task / "hidden/test_hidden.py").write_text(HIDDEN)
            (task / "task.json").write_text(json.dumps({
                "id": name, "language": "python", "file": "bill.py", "function": "bill",
                "request": "Charge at least 1.", "test": "python3 -m unittest",
            }))
        (self.root / "bin").mkdir()
        stub = self.root / "bin/claude"
        stub.write_text(STUB)
        stub.chmod(0o755)

    def run_study(self, code=DONE, out="out", *extra):
        env = dict(os.environ, PATH=f"{self.root / 'bin'}{os.pathsep}{os.environ['PATH']}",
                   STUB_LOG=str(self.root / "stub.jsonl"), STUB_CODE=code)
        command = [sys.executable, str(HERE / "feedback.py"), "--tasks", str(self.root / "tasks"),
                   "--out", str(self.root / out), "--crapy", CRAPY, "--model", "stub", *extra]
        run = subprocess.run(command, env=env, capture_output=True, text=True)
        self.assertEqual(run.returncode, 0, run.stderr)
        return [json.loads(line) for line in (self.root / out / "records.jsonl").read_text().splitlines()]

    def calls(self):
        return [json.loads(line) for line in (self.root / "stub.jsonl").read_text().splitlines()]

    def test_every_arm_gets_the_same_request_and_only_the_check_differs(self):
        records, calls = self.run_study(), self.calls()
        self.assertEqual(len(records), 12)
        plan = [(r["task"], r["repeat"], r["arm"]) for r in records]
        self.assertEqual(len(set(plan)), 12)
        firsts = [records[i]["arm"] for i in range(0, 12, 3)]
        self.assertEqual(set(firsts), set(ARMS), "each arm goes first at least once")
        self.assertEqual(len({json.dumps(c["args"]) for c in calls}), 1)
        self.assertIn("Charge at least 1.", " ".join(calls[0]["args"]))
        self.assertNotIn("crapy", " ".join(calls[0]["args"]).lower())
        self.assertTrue(all(c["crapy"] is None for c in calls))
        self.assertFalse([f for c in calls for f in c["files"] if "hidden" in f])
        shown = {r["arm"]: c["check"] for r, c in zip(records, calls)}
        self.assertNotIn("cognitive", shown["none"])
        self.assertIn("bill.py:1 bill", shown["hints"])
        self.assertIn("  Extract lines", shown["hints"])
        without = [line for line in shown["hints"].splitlines() if not line.startswith("  ")]
        self.assertEqual(shown["crapy"].splitlines(), without)
        codes = {r["arm"]: c["code"] for r, c in zip(records, calls)}
        self.assertEqual(codes, {"none": 0, "crapy": 1, "hints": 1})

    def test_a_record_keeps_what_the_study_needs(self):
        for record in self.run_study():
            self.assertTrue(record["tests_pass"], "the original test runs, not the one the agent broke")
            self.assertTrue(record["hidden_pass"])
            self.assertEqual(record["check_calls"], 1)
            self.assertEqual(record["hints_shown"], int(record["arm"] == "hints"))
            self.assertGreater(record["cognitive_before"], 20)
            self.assertEqual(record["cognitive_after"], record["cognitive_before"])
            self.assertEqual((record["functions_before"], record["functions_after"]), (1, 1))
            self.assertEqual(record["usd"], 0.5)
            self.assertEqual(record["tokens"]["output"], 7)
            final = self.root / "out/final" / f"{record['task']}-{record['repeat']}-{record['arm']}" / "bill.py"
            self.assertEqual(final.read_text(), DONE)

    def test_code_that_fails_or_does_not_parse_is_recorded_as_a_failure(self):
        for record in self.run_study(BASE, "plain", "--repeats", "1"):
            self.assertEqual((record["tests_pass"], record["hidden_pass"]), (True, False))
        for record in self.run_study("def bill(:\n", "broken", "--repeats", "1"):
            self.assertEqual((record["tests_pass"], record["hidden_pass"]), (False, False))
            self.assertIsNone(record["cognitive_after"])

    def test_a_warning_is_shown_but_does_not_fail_the_check(self):
        # The first loop alone passes the limits and stays above the warning level.
        second = BASE.index("    for item in items:\n        if item[\"kind\"] == \"food\" and")
        for name in ("py-a", "py-b"):
            path = self.root / "tasks" / name / "repo/bill.py"
            path.write_text(BASE[:second] + "    return total\n")
        records, calls = self.run_study(DONE, "warned", "--repeats", "1"), self.calls()
        for record, call in zip(records, calls):
            self.assertEqual(call["code"], 0)
            self.assertEqual("Warning  bill.py:1 bill" in call["check"], record["arm"] != "none")

    def test_an_interrupted_study_resumes_without_repeating_a_trial(self):
        self.run_study()
        path = self.root / "out/records.jsonl"
        lines = path.read_text().splitlines(True)
        path.write_text("".join(lines[:5]))
        again = self.run_study()
        self.assertEqual(len(self.calls()), 12 + 7)
        self.assertEqual([r["order"] for r in again], list(range(1, 13)))


if __name__ == "__main__":
    unittest.main()

"""Purpose: Check that every fragmentation triple keeps its behavior and its size.
Invariants: The base, the trivial split and the genuine extraction agree with one oracle on every input.
Verify: python3 -m unittest discover -s benchmark -p test_fragmentation.py
"""

import ast
import importlib
import inspect
import json
import subprocess
import tempfile
import unittest
from pathlib import Path

import run
from fragmentation import TRIPLES

ROOT = Path(__file__).resolve().parents[1]
CLI = ROOT / "target/release/crapy"


def scan(entry):
    """The functions of one variant, measured as CRAPy sees them in a file of their own."""
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "task.py"
        path.write_text("\n\n".join(run.task(entry).values()))
        report = json.loads(subprocess.run([CLI, path, "--json"], capture_output=True, text=True).stdout)
    return {f["name"]: f for f in report["files"][0]["functions"]}


class Triples(unittest.TestCase):
    def test_there_are_ten_named_triples_with_a_reason(self):
        self.assertEqual(len(TRIPLES), 10)
        self.assertEqual(len({t.name for t in TRIPLES}), 10)
        for t in TRIPLES:
            self.assertGreaterEqual(len(t.why_trivial.split()), 8, t.name)
            self.assertGreaterEqual(len(t.why_genuine.split()), 8, t.name)
        self.assertEqual(sum(bool(t.adapter) for t in TRIPLES), 1)

    def test_all_variants_match_the_oracle(self):
        for t in TRIPLES:
            self.assertGreaterEqual(len(t.inputs), 30, t.name)
            answers = set()
            for args in t.inputs:
                expected = t.oracle(*args)
                answers.add(repr(expected))
                for variant in (t.base, t.trivial, t.genuine):
                    actual = variant(*args)
                    self.assertEqual((type(actual), actual), (type(expected), expected), f"{variant.__name__}{args}")
            self.assertGreaterEqual(len(answers), 4, f"{t.name}: the inputs barely exercise it")

    def test_the_oracle_is_written_apart_from_the_variants(self):
        for t in TRIPLES:
            used = {n.id for n in ast.walk(ast.parse(inspect.getsource(t.oracle).strip())) if isinstance(n, ast.Name)}
            own = set(run.task(t.base)) | set(run.task(t.trivial)) | set(run.task(t.genuine))
            self.assertFalse(used & own, t.name)

    def test_each_base_is_one_function_worth_splitting(self):
        for t in TRIPLES:
            base = scan(t.base)
            self.assertEqual(len(base), 1, t.name)
            self.assertTrue(12 <= base[t.base.__name__]["cognitive"] <= 30, f"{t.name}: {base[t.base.__name__]['cognitive']}")
            self.assertGreater(len(scan(t.trivial)), 1, t.name)
            self.assertGreater(len(scan(t.genuine)), 1, t.name)

    def test_the_splits_vary(self):
        self.assertGreaterEqual(len({t.pattern for t in TRIPLES}), 5)
        self.assertTrue(all(t.pattern in importlib.import_module("fragmentation").PATTERNS for t in TRIPLES))


if __name__ == "__main__":
    unittest.main()

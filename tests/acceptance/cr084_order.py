# Purpose: Keep ambiguous functions in source order when their start lines tie.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr084_order.py -v
"""Compare both sides of edits to repeated JavaScript declarations."""

import json
import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"
GIT = ["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "core.hooksPath=/dev/null", "-c", "protocol.file.allow=always"]


class Repository(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name).resolve() / "work"
        self.root.mkdir()
        self.git("init", "-q")

    def write(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        return path

    def git(self, *args, cwd=None):
        subprocess.run([*GIT, *args], cwd=cwd or self.root, check=True, capture_output=True)

    def commit(self):
        self.git("add", ".")
        self.git("commit", "-qm", "base")

    def crapy(self, *args, **options):
        return subprocess.run([CRAPY, *args], cwd=self.root, capture_output=True, text=True, **options)

    def report(self, *args):
        run = self.crapy(*args, "--json")
        return run.returncode, json.loads(run.stdout)


class Order(Repository):
    def compare(self, block, names, padding=""):
        self.write("a.js", block * 2)
        self.commit()
        self.write("a.js", padding + block.replace("return 1", "return 2") * 2)
        code, change = self.report(".", "--diff", "--ratchet", "--functions")
        self.assertEqual((code, change["verdict"]), (0, "continue"))
        self.assertEqual(change["candidate"]["errors"], [])
        functions = change["candidate"]["files"][0]["functions"]
        self.assertEqual([f["name"] for f in functions], names * 2)
        self.assertEqual(change["errors"], [])
        unmatched = change["comparison"]["unmatched"]
        actual = []
        for message in unmatched:
            match = re.match(r"a\.js:(\d+) The function (\w+) in the (base|candidate) has 2 possible matches", message)
            self.assertIsNotNone(match, message)
            line, name, side = match.groups()
            actual.append((side, int(line), name))
        shift = padding.count("\n")
        base = [("base", f["line"] - shift, f["name"]) for f in functions]
        candidate = [("candidate", f["line"], f["name"]) for f in functions]
        self.assertEqual(actual, base + candidate)
        return unmatched

    def test_enclosing_function_precedes_its_child(self):
        block = "function outer() { function inner() { return 1; }\n return inner();\n}\n"
        self.compare(block, ["outer", "inner"])

    def test_shifted_declarations_keep_all_three_levels_in_order(self):
        block = (
            "function assemble() { function wrap() { function read() { return 1; }\n"
            " return read(); }\n"
            " return wrap(); }\n"
        )
        self.compare(block, ["assemble", "wrap", "read"], padding="\n\n")

    def test_earlier_sibling_precedes_a_longer_function(self):
        block = "function z() { return 1; } function a() {\n return 1;\n}\n"
        self.compare(block, ["z", "a"])

    def test_distinct_lines_keep_candidate_locations_in_order(self):
        block = "function outer() {\n function inner() { return 1; }\n return inner();\n}\n"
        places = self.compare(block, ["outer", "inner"])
        self.assertIn("a.js:1, a.js:5", places[0])
        self.assertIn("a.js:2, a.js:6", places[1])

    def test_unique_nested_functions_still_match(self):
        block = "function outer() { function inner() { return 1; }\n return inner();\n}\n"
        self.write("a.js", block)
        self.commit()
        self.write("a.js", block.replace("return 1", "return 2"))
        code, change = self.report(".", "--diff", "--ratchet", "--functions")
        self.assertEqual((code, change["errors"]), (0, []))

    def test_incomplete_nested_declaration_is_rejected(self):
        self.write("a.js", "function outer() { return 1; }\n")
        self.commit()
        self.write("a.js", "function outer() { function inner( {\n")
        code, change = self.report(".", "--diff", "--ratchet", "--functions")
        self.assertEqual((code, change["verdict"]), (2, "unverified"))
        self.assertRegex(" ".join(change["candidate"]["errors"]), r"a\.js: .*parser rejected")


if __name__ == "__main__":
    unittest.main()

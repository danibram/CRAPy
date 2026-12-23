# Purpose: Check that extraction hints decline a block whose closure must see a later change.
# Invariants: Standard library and the built CLI only. Each case has one possible block, so the names decide the result.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr088_captures.py -v
"""Compare hints for closures that read a name the caller changes after the block."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"

JAVASCRIPT = """function f(total, xs) {{
  {before}
  if (total) {{
    if (total > 0) {{
      if (total < 10) {{ {body} }}
    }}
  }}
  {after}
}}
"""

PYTHON = """def f(total, xs):
    {before}
    if total:
        if total > 0:
            if total < 10:
                {body}
    {after}
"""


class Hints(unittest.TestCase):
    def extract(self, name, code, limit=5):
        """Return None when no block is proposed, or its inputs and outputs."""
        with tempfile.TemporaryDirectory() as folder:
            (Path(folder) / name).write_text(code)
            (Path(folder) / "policy.toml").write_text(f"hints = true\ncognitive = {limit}\n")
            run = subprocess.run([CRAPY, name, "--json", "--config", "policy.toml"], cwd=folder, capture_output=True, text=True)
        report = json.loads(run.stdout)
        self.assertEqual(report["errors"], [])
        found = [hint["extract"] for hint in report["hints"] if hint["function"] == "f"]
        self.assertEqual(len(found), 1, code)
        return found[0] and (" ".join(found[0]["inputs"]), " ".join(found[0]["outputs"]))

    def javascript(self, before, body, after, expected, name="a.js"):
        code = JAVASCRIPT.format(before=before, body=body, after=after)
        with self.subTest(file=name, code=code):
            self.assertEqual(self.extract(name, code), expected)

    def test_a_captured_name_that_changes_later_is_declined(self):
        for name in ("a.js", "a.ts", "a.tsx"):
            self.javascript("let read;", "read = () => late;", "var late = 3; return read();", None, name)
            self.javascript("let read; let late = 1;", "read = () => late;", "late = 3; return read();", None, name)
            self.javascript("let read; var late = 1;", "read = () => late;", "late++; return read();", None, name)
            self.javascript("let read; let late = 1;", "read = function () { return late; };", "for (late of xs) { log(late); } return read();", None, name)
            self.javascript("let read; let late = 1;", "read = { get() { return late; } };", "late = 3; return read.get();", None, name)

    def test_a_captured_name_that_another_closure_changes_is_declined(self):
        self.javascript("let read; let late = 1; const set = () => { late = 3; };", "read = () => late;", "set(); return read();", None)

    def test_a_captured_name_that_never_changes_again_is_an_input(self):
        self.javascript("let read; let late = 1; late = 2;", "read = () => late;", "return read();", ("late read total", "read"))
        self.javascript("let read; const late = 1;", "read = () => late;", "return read() + late;", ("late read total", "read"))

    def test_a_name_read_at_once_is_an_input_even_if_it_changes_later(self):
        self.javascript("let late = 1;", "use(late);", "late = 3; return late;", ("late total", ""))

    def test_a_later_name_in_another_scope_does_not_matter(self):
        self.javascript("let read; const late = 1;", "read = () => late;", "{ let late = 2; late = 3; use(late); } return read();", ("late read total", "read"))

    def test_python_closures_follow_the_same_rule(self):
        changed = PYTHON.format(before="read = None; late = 1", body="read = lambda: late", after="late = 3; return read()")
        self.assertIsNone(self.extract("a.py", changed))
        fixed = PYTHON.format(before="read = None; late = 1", body="read = lambda: late", after="return read()")
        self.assertEqual(self.extract("a.py", fixed), ("late read total", "read"))


if __name__ == "__main__":
    unittest.main()

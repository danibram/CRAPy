# Purpose: Check that extraction hints keep a var alive between iterations.
# Invariants: Standard library and the built CLI only. Each case has one possible block, so the names decide the result.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr088_hoisting.py -v
"""Compare hints for a var whose first declaration is inside a loop."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"

JAVASCRIPT = """function f(xs) {{
  for (const x of xs) {{
    {before}
    if (x) {{
      if (x > 0) {{ {body} }}
      else {{ log(x); }}
    }}
  }}
  return {after};
}}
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

    def check(self, before, body, after, expected):
        for name in ("a.js", "a.ts"):
            code = JAVASCRIPT.format(before=before, body=body, after=after)
            with self.subTest(file=name, code=code):
                self.assertEqual(self.extract(name, code), expected)

    def test_a_var_without_a_value_keeps_the_previous_one(self):
        self.check("var i;", "log(i); var i = x;", "0", ("i x", "i"))
        self.check("var i;", "log(i); i = x;", "0", ("i x", "i"))
        self.check("", "log(i); var i = x;", "0", ("i x", "i"))

    def test_a_var_that_starts_again_is_not_an_output(self):
        self.check("var i = 0;", "log(i); i = x;", "0", ("i x", ""))
        self.check("", "var i = x; log(i);", "0", ("x", ""))

    def test_a_var_read_after_the_loop_is_an_output(self):
        self.check("var i = 0;", "log(i); i = x;", "i", ("i x", "i"))

    def test_a_let_starts_again_in_each_iteration(self):
        self.check("let i;", "log(i); i = x;", "0", ("i x", ""))


if __name__ == "__main__":
    unittest.main()

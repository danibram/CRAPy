# Purpose: Check that extraction hints drop a repeated var only when its old value never matters.
# Invariants: Standard library and the built CLI only. Each case has one possible block, so the names decide the result.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr081_var.py -v
"""Compare the inputs and outputs of one extraction that declares the same var again."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"

# Each caller holds two short guards and one loop. Only the loop is long enough to extract.
JAVASCRIPT = """function f(xs, rate) {{
  let total = 0; const scale = rate * 2; {before}
  if (!xs) {{ return 0; }}
  if (xs.length > 9) {{ log(xs); }}
  for ({kind} x of xs) {{
    if (x) {{
      {body}
    }}
  }}
  return {after};
}}
"""
PYTHON = """def f(xs, rate):
    total = 0; scale = rate * 2
    {before}
    if not xs: return 0
    if len(xs) > 9: log(xs)
    for x in xs:
        if x:
            {body}
    return {after}
"""


def extraction(name, code, limit):
    with tempfile.TemporaryDirectory() as folder:
        (Path(folder) / name).write_text(code)
        (Path(folder) / "policy.toml").write_text(f"hints = true\ncognitive = {limit}\n")
        run = subprocess.run([CRAPY, name, "--json", "--config", "policy.toml"], cwd=folder, capture_output=True, text=True)
    report = json.loads(run.stdout)
    assert not report["errors"], report["errors"]
    found = [hint["extract"] for hint in report["hints"] if hint["function"].lower() == "f"]
    assert len(found) == 1 and found[0], (code, report["hints"])
    return set(found[0]["inputs"]), set(found[0]["outputs"])


class Values(unittest.TestCase):
    def check(self, name, code, inputs, outputs="", limit=4):
        with self.subTest(file=name, code=code):
            self.assertEqual(extraction(name, code, limit), (set(inputs.split()), set(outputs.split())))

    def javascript(self, body, inputs, outputs="", before="", after="0", kind="const"):
        self.check("a.js", JAVASCRIPT.format(body=body, before=before, after=after, kind=kind), inputs, outputs)

    def python(self, body, inputs, outputs="", before="pass", after="0", limit=4):
        self.check("a.py", PYTHON.format(body=body, before=before, after=after), inputs, outputs, limit)

    def test_a_repeated_var_that_starts_again_is_not_an_input(self):
        loop = "for (var i = 0; i < x; i++) log(i);"
        for block, inputs in ((loop, "x"), (loop + " log(i);", "x"), ("var i = x; log(i);", "xs")):
            self.javascript(block, inputs, before="var i = 5; log(i);")

    def test_a_repeated_var_keeps_the_values_that_matter(self):
        loop = "for (var i = 0; i < x; i++) log(i);"
        # The block can be skipped, so the helper has to return the value it received.
        self.javascript(loop, "x i", "i", before="var i = 5;", after="i")
        self.javascript(loop, "x i", "i", before="var i = 5; const show = () => i;", after="show()")
        self.javascript("if (x > 1) { var i = 0; } log(i);", "x i", "i", before="var i = 5;", after="i")
        self.javascript("log(i); var i = x;", "xs i", before="var i = 5;")


if __name__ == "__main__":
    unittest.main()

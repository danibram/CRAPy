# Purpose: Check that extraction hints know local functions, imports and names that outlive a loop.
# Invariants: Standard library and the built CLI only. Each case has one possible block, so the names decide the result.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr078_names.py -v
"""Compare the inputs and outputs of one extraction for names bound by definitions and loops."""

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

    def test_a_local_function_is_a_value(self):
        self.javascript("total += g(x);", "xs total g", "total", before="function g(y) { return y * scale; }", after="total")
        self.python("run(g, x)", "xs g", before="def g(y): return y * scale")
        self.python("run(g(x))", "xs g", before="class g: pass")
        self.python("run(g.dumps(x))", "xs g", before="import json as g")
        self.python("run(json.dumps(x))", "xs json", before="import json")

    def test_a_python_loop_leaves_its_name_behind(self):
        self.python("run(x)", "xs", "x", after="x")
        self.python("run(x)", "xs", after="[x for x in rate]")
        self.python("run(x)", "xs", after="(lambda x: x)(rate)")

    def test_a_var_loop_leaves_its_name_behind(self):
        self.javascript("run(x);", "xs", "x", after="x", kind="var")
        self.javascript("run(x);", "xs", after="x", kind="const")

    def test_a_comprehension_keeps_its_own_names(self):
        self.python("run([scale for scale in x])", "xs", limit=6)


if __name__ == "__main__":
    unittest.main()

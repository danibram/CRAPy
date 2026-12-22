# Purpose: Check that extraction hints follow the scope rules of defaults and class bodies.
# Invariants: Standard library and the built CLI only. Each case has one possible block, so the names decide the result.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr081_scopes.py -v
"""Compare the inputs and outputs of one extraction when a closure has defaults or lives in a class."""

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

    def test_a_javascript_default_reads_its_name_when_called(self):
        for before in ("const show = (v = total) => v;", "function show(v = total) { return v; }", "const show = ({ v = total } = {}) => v;", "const show = ([v = total] = []) => v;"):
            self.javascript("total += x;", "xs total", "total", before=before, after="show()")

    def test_a_python_default_reads_its_name_at_once(self):
        self.python("total += x", "xs total", before="show = lambda v=total: v", after="show()")
        self.python("total += x", "xs total", "total", before="show = lambda: total", after="show()")

    def test_a_parameter_is_visible_in_the_defaults_after_it(self):
        self.javascript("run((scale, y = scale) => y);", "xs")
        self.javascript("run((y = scale, scale) => y);", "xs")
        self.javascript("run((a, y = scale) => y);", "xs scale")
        self.python("run(lambda scale, y=scale: y)", "xs scale")

    def test_a_class_attribute_is_not_visible_in_its_methods(self):
        view = "\n    class View:\n        total = 1\n        def read(self): return total\n    pass"
        self.python("total += x", "xs total", "total", before="pass" + view, after="View().read()")
        own = "\n    class View:\n        def read(self):\n            total = 1\n            return total\n    pass"
        self.python("total += x", "xs total", before="pass" + own, after="View().read()")
        body = "\n    class View:\n        first = total\n    pass"
        self.python("total += x", "xs total", before="pass" + body, after="View()")


if __name__ == "__main__":
    unittest.main()

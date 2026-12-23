# Purpose: Check that extraction hints treat the underscore as a name where the language does.
# Invariants: Standard library and the built CLI only. Each case has one possible block, so the names decide the result.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr081_underscore.py -v
"""Compare the inputs and outputs of one extraction that uses an underscore."""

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

    def test_an_underscore_is_a_name_where_the_language_says_so(self):
        self.python("print(_(x))", "xs _", before="from gettext import gettext as _")
        self.python("print(_(x))", "xs _", before="_ = rate")
        self.python("print(x)", "xs", before="_, other = rate")
        self.javascript("total += _.sum(x);", "xs total _", "total", before="const _ = rate;", after="total")

    def test_the_blank_identifier_of_go_is_not_a_name(self):
        code = "package p\n\nfunc f(xs []int, rate int) int {\n\ttotal := 0\n\tif xs == nil { return 0 }\n\tif len(xs) > 9 { log(xs) }\n\tfor _, x := range xs {\n\t\tif x > 0 {\n\t\t\t_, y := pair(x)\n\t\t\ttotal += y\n\t\t}\n\t}\n\treturn total\n}\n"
        self.check("a.go", code, "xs total", "total")


if __name__ == "__main__":
    unittest.main()

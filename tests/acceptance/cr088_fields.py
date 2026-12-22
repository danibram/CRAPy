# Purpose: Check that extraction hints read an instance field initializer when the class is instantiated.
# Invariants: Standard library and the built CLI only. Each case has one possible block, so the names decide the result.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr088_fields.py -v
"""Compare hints for classes whose fields read a name the block changes."""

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

    def check(self, before, after, expected, name="a.js"):
        code = JAVASCRIPT.format(before=before, body="total++;", after=after)
        with self.subTest(file=name, code=code):
            self.assertEqual(self.extract(name, code), expected)

    def test_an_instance_field_reads_the_changed_name_later(self):
        for name in ("a.js", "a.ts", "a.tsx"):
            self.check("class View { value = total; }", "return new View().value;", ("total", "total"), name)
            self.check("const View = class { value = total; };", "return new View().value;", ("total", "total"), name)
            self.check("class View { #value = total; read() { return this.#value; } }", "return new View().read();", ("total", "total"), name)
            self.check("class View { value = { deep: [total] }; }", "return new View().value;", ("total", "total"), name)

    def test_a_static_field_reads_the_name_at_once(self):
        for text in ("static value = total;", "static { log(total); }", "[total] = 1;"):
            self.check(f"class View {{ {text} }}", "return View;", ("total", ""))

    def test_a_field_name_is_not_a_read(self):
        self.check("class View { total = 1; }", "return View;", ("total", ""))


if __name__ == "__main__":
    unittest.main()

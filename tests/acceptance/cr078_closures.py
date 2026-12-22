# Purpose: Check that extraction hints see the values a closure takes from the function around it.
# Invariants: Standard library and the built CLI only. Each case has one possible block, so the names decide the result.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr078_closures.py -v
"""Compare the inputs and outputs of one extraction when closures read, hide or change names."""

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
OTHERS = {
    "a.rs": """fn f(xs: &[i32], rate: i32) -> i32 {{
    let scale = rate * 2;
    if xs.is_empty() {{ return 0; }}
    if xs.len() > 9 {{ log(xs); }}
    for x in xs {{
        if *x > 0 {{
            {body}
        }}
    }}
    0
}}
""",
    "a.go": """package a
func f(xs []int, rate int) int {{
    scale := rate * 2
    if xs == nil {{ return 0 }}
    if len(xs) > 9 {{ log(xs) }}
    for _, x := range xs {{
        if x > 0 {{
            {body}
        }}
    }}
    return 0
}}
""",
    "A.java": """class A {{
  int f(int[] xs, int rate) {{
    int scale = rate * 2;
    if (xs == null) {{ return 0; }}
    if (xs.length > 9) {{ log(xs); }}
    for (int x : xs) {{
      if (x > 0) {{
        {body}
      }}
    }}
    return 0;
  }}
}}
""",
    "a.cs": """class A {{
  int F(int[] xs, int rate) {{
    int scale = rate * 2;
    if (xs == null) {{ return 0; }}
    if (xs.Length > 9) {{ Log(xs); }}
    foreach (int x in xs) {{
      if (x > 0) {{
        {body}
      }}
    }}
    return 0;
  }}
}}
""",
    "a.cpp": """int f(std::vector<int> xs, int rate) {{
  int scale = rate * 2;
  if (xs.empty()) {{ return 0; }}
  if (xs.size() > 9) {{ log(xs); }}
  for (int x : xs) {{
    if (x > 0) {{
      {body}
    }}
  }}
  return 0;
}}
""",
}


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

    def test_a_closure_reads_the_names_around_it(self):
        self.javascript("run(() => x * scale);", "xs scale")
        self.javascript("run(function () { return () => scale; });", "xs scale")
        self.javascript("run((y = scale) => y);", "xs scale")
        self.javascript("run(() => this.rate);", "xs this")
        self.python("run(lambda: x * scale)", "xs scale")
        self.python("run(lambda y=scale: y)", "xs scale")

    def test_a_closure_keeps_its_own_names(self):
        for body in ("run((scale) => x * scale);", "run(() => { const scale = 1; return scale; });", "run(() => ({ scale: x }));",
                     "run(() => x.scale);", "run(function () { return this.rate; });", "run(({ scale }) => scale);"):
            self.javascript(body, "xs")
        self.python("run(lambda scale: x * scale)", "xs")

    def test_a_closure_changes_a_name_of_the_caller(self):
        self.javascript("run(() => { total += x; });", "xs total", "total", after="total")
        self.javascript("total += x;", "xs total", "total", after="run(() => total)")
        self.javascript("total += x;", "xs total", "total", before="const show = () => total;", after="show()")

    def test_every_language_sees_captured_names(self):
        for name, captured, own in (
            ("a.rs", "run(|| x * scale);", "run(|scale: i32| x * scale);"),
            ("a.go", "run(func() int { return x * scale })", "run(func(scale int) int { return x * scale })"),
            ("A.java", "run(() -> x * scale);", "run((scale2) -> x * scale2);"),
            ("a.cs", "Run(() => x * scale);", "Run((int scale2) => x * scale2);"),
            ("a.cpp", "run([&]() { return x * scale; });", "run([](int scale) { return scale; });"),
        ):
            self.check(name, OTHERS[name].format(body=captured), "xs scale")
            self.check(name, OTHERS[name].format(body=own), "xs")


if __name__ == "__main__":
    unittest.main()

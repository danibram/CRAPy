# Purpose: Bound the work and the stack that extraction hints add to a scan.
# Invariants: Standard library and the built CLI only. The limits leave room for a debug build.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr078_cost.py -v
"""Scan long unions, deep code and many functions with hints on and off."""

import json
import os
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"


def scan(name, code, policy, seconds=60):
    with tempfile.TemporaryDirectory() as folder:
        (Path(folder) / name).write_text(code)
        (Path(folder) / "policy.toml").write_text(policy)
        start = time.monotonic()
        run = subprocess.run([CRAPY, name, "--json", "--config", "policy.toml"], cwd=folder, capture_output=True, timeout=seconds)
    return run.returncode, json.loads(run.stdout or b"{}"), time.monotonic() - start


class Cost(unittest.TestCase):
    def compare(self, name, code, policy=""):
        code_off, off, plain = scan(name, code, policy)
        code_on, on, hinted = scan(name, code, "hints = true\n" + policy)
        self.assertEqual((code_on, on.get("findings")), (code_off, off["findings"]))
        self.assertLess(hinted, 3 * plain + 3, f"{plain:.1f} s without hints")
        return on["hints"]

    def test_a_long_union_does_not_exhaust_the_stack(self):
        guards = "  if (x) { console.log(x); }\n" * 21
        union = " | ".join(map(str, range(40000)))
        self.assertEqual(len(self.compare("a.ts", f"function f(x: boolean) {{\n  type Key = {union};\n{guards}}}\n")), 1)

    def test_many_functions_cost_their_own_size(self):
        code = "".join(f"function f{i}(x) {{\n  if (x) {{\n    use(x);\n  }}\n}}\n" for i in range(6000))
        self.assertEqual(len(self.compare("a.js", code, "cognitive = 0\n")), 6000)

    def test_many_methods_cost_their_own_size(self):
        code = "".join(f"  m{i}(x) {{\n    if (x) {{\n      use(x);\n    }}\n  }}\n" for i in range(6000))
        self.assertEqual(len(self.compare("a.js", f"class A {{\n{code}}}\n", "cognitive = 0\n")), 6000)

    def test_one_long_function_costs_its_own_size(self):
        code = "".join(f"  if (x) {{\n    use(x, {i});\n  }}\n" for i in range(6000))
        self.assertEqual(len(self.compare("a.js", f"function f(x) {{\n{code}}}\n")), 1)


if __name__ == "__main__":
    unittest.main()

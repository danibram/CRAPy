# Purpose: Check duplicate branches that await a call with an imported type.
# Invariants: Standard library and the built CLI only. Whitespace inside a type argument cannot change the gate.
# Verify: python3 -I tests/acceptance/cr083_await.py -v
"""Compare awaited calls that end at a line break."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"


def scan(code, name="a.ts"):
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        (root / name).write_text(code)
        run = subprocess.run([CRAPY, name, "--json"], cwd=root, capture_output=True, text=True)
    return run.returncode, json.loads(run.stdout)


def branches(first, second):
    return f"""async function f(b: boolean) {{
    if (b) {{
        return await {first}
    }} else {{
        return await {second}
    }}
}}
"""


class AwaitedCalls(unittest.TestCase):
    def check_duplicate(self, first, second, name):
        status, report = scan(branches(first, second), name)
        self.assertEqual(report["errors"], [])
        function = report["files"][0]["functions"][0]
        self.assertEqual((function["identical_branches"], function["calls"], function["fan_out"]), (1, 2, 1))
        self.assertEqual((status, report["verdict"]), (1, "review"))
        self.assertEqual([finding["metric"] for finding in report["findings"]], ["identical_branches"])

    def test_whitespace_before_the_closing_bracket_keeps_both_branches_identical(self):
        for name, call, gap in (
            ("a.ts", "original<typeof import(/* note */ 'x')>(b)", " "),
            ("a.tsx", 'load<import("./schema").Row>(b)', "\n        "),
            ("a.mts", "client.read<typeof import('./db').default>(b)", "\t"),
        ):
            with self.subTest(name=name, call=call, gap=gap):
                self.check_duplicate(call, call.replace(">(b)", gap + ">(b)"), name)

    def test_compact_calls_trigger_review(self):
        call = "original<typeof import(/* note */ 'x')>(b)"
        self.check_duplicate(call, call, "a.ts")

    def test_different_modules_keep_the_branches_distinct(self):
        status, report = scan(branches("load<typeof import('./a')>(b)", "load<typeof import('./b')>(b)"))
        self.assertEqual((status, report["verdict"], report["errors"]), (0, "continue", []))
        self.assertEqual(report["files"][0]["functions"][0]["identical_branches"], 0)

    def test_runtime_comparisons_keep_the_dynamic_import(self):
        for expr in ("await x < import('a').T > (1)", "await x < typeof import('a') >(1)"):
            with self.subTest(expr=expr):
                status, report = scan(f"async function f(x) {{\n    return {expr}\n}}\n")
                self.assertEqual((status, report["verdict"], report["errors"]), (0, "continue", []))
                file = report["files"][0]
                self.assertNotIn("typescript_import_type", file.get("syntax_adaptations", []))
                self.assertEqual(file["functions"][0]["calls"], 1)

    def test_invalid_import_types_stay_unverified(self):
        for arg in ("", "path"):
            with self.subTest(arg=arg):
                status, report = scan(f"async function f() {{\n    return await load<typeof import({arg}) >()\n}}\n")
                self.assertEqual((status, report["verdict"]), (2, "unverified"))
                self.assertTrue(any("parser rejected" in error for error in report["errors"]), report["errors"])


if __name__ == "__main__":
    unittest.main()

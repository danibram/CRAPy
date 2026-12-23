# Purpose: Reject type arguments on import itself in an imported type.
# Invariants: Standard library and the built CLI only. The surrounding call can take type arguments.
# Verify: python3 -I tests/acceptance/cr083_generics.py -v
"""Check what may appear between import and its module specifier."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"


def scan(expr, name="a.ts"):
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        (root / name).write_text(f"function f() {{ return {expr}; }}\n")
        run = subprocess.run([CRAPY, name, "--json"], cwd=root, capture_output=True, text=True)
    return run.returncode, json.loads(run.stdout)


class ImportTypes(unittest.TestCase):
    def check_rejected(self, expr, name):
        status, report = scan(expr, name)
        self.assertEqual((status, report["verdict"]), (2, "unverified"))
        self.assertTrue(any("parser rejected" in error for error in report["errors"]), report["errors"])

    def test_import_cannot_take_type_arguments(self):
        for name, expr in (
            ("a.ts", "original<typeof import<T>(/* note */ 'x')>()"),
            ("a.tsx", "load<import<Row>('./db').Schema>()"),
            ("a.ts", 'read<typeof import<Foo, Bar>("./x").default>()'),
            ("a.tsx", "load<typeof import /* source */ <Box<T>>('pkg')>()"),
        ):
            with self.subTest(name=name, expr=expr):
                self.check_rejected(expr, name)

    def test_the_outer_call_can_take_an_imported_type(self):
        for expr in (
            "original<typeof import(/* note */ 'x')>()",
            "load<import('./db').Schema>()",
            "load<typeof import /* source */ ('pkg')>()",
        ):
            with self.subTest(expr=expr):
                status, report = scan(expr)
                self.assertEqual((status, report["verdict"], report["errors"]), (0, "continue", []))
                file = report["files"][0]
                self.assertIn("typescript_import_type", file.get("syntax_adaptations", []))
                self.assertEqual(file["functions"][0]["calls"], 1)

    def test_invalid_module_specifiers_stay_unverified(self):
        for args in ("", "path", "'x', 'y'"):
            with self.subTest(args=args):
                self.check_rejected(f"load<typeof import({args})>()", "a.ts")


if __name__ == "__main__":
    unittest.main()

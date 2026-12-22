# Purpose: Accept comments after imported types in generic calls.
# Invariants: Standard library and the built CLI only. Comments count toward TODOs and cannot hide broken syntax.
# Verify: python3 -I tests/acceptance/cr083_comments.py -v
"""Check block and line comments before the next type argument or closing bracket."""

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


class Comments(unittest.TestCase):
    def check_call(self, expr, name, todos):
        status, report = scan(expr, name)
        self.assertEqual((status, report["verdict"], report["errors"]), (0, "continue", []))
        file = report["files"][0]
        self.assertIn("typescript_import_type", file.get("syntax_adaptations", []))
        self.assertEqual(file["functions"][0]["calls"], 1)
        self.assertEqual(file["todo_comments"], todos)

    def test_comments_after_an_imported_type_keep_the_call(self):
        for name, expr, todos in (
            ("a.ts", "original<typeof import('x') /* note */>()", 0),
            ("a.tsx", "load<typeof import('./db').default // TODO check cache\n>()", 1),
            ("a.ts", "read<import('./types').Row /* row */, number>()", 0),
            ("a.tsx", "load<typeof import('pkg') /* TODO */ /* FIXME */>()", 2),
        ):
            with self.subTest(name=name, expr=expr):
                self.check_call(expr, name, todos)

    def test_comments_inside_import_and_plain_whitespace_still_work(self):
        for expr, todos in (
            ("original<typeof import(/* note */ 'x')>()", 0),
            ("load<typeof import('pkg' /* TODO */)>()", 1),
            ("load<typeof import('./db').default\n>()", 0),
            ("read<import('./types').Row , number>()", 0),
        ):
            with self.subTest(expr=expr):
                self.check_call(expr, "a.ts", todos)

    def test_comments_cannot_hide_invalid_type_arguments(self):
        for expr in (
            "load<typeof import(path) /* note */>()",
            "load<typeof import('x') /* note */ garbage>()",
            "load<typeof import('x') /* note */ + Other>()",
        ):
            with self.subTest(expr=expr):
                status, report = scan(expr)
                self.assertEqual((status, report["verdict"]), (2, "unverified"))
                self.assertTrue(any("parser rejected" in error for error in report["errors"]), report["errors"])


if __name__ == "__main__":
    unittest.main()

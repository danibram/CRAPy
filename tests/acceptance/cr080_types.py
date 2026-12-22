# Purpose: Check that TypeScript import assignments and import types are edges of the module graph.
# Invariants: Standard library and the built CLI only. Package names never become edges.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr080_types.py -v
"""Scan two modules joined by each TypeScript way to name another module."""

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
        (root / "pkg").mkdir()
        (root / name).write_text(code)
        (root / "pkg/index.ts").write_text("import '../a';\nexport type Other = number;\nexport const x = 1;\n")
        run = subprocess.run([CRAPY, ".", "--context", "--json"], cwd=root, capture_output=True, text=True)
    report = json.loads(run.stdout)
    assert not report["errors"], report["errors"]
    imports = next(file for file in report["files"] if file["path"] == name)["imports"]
    return report["modules"], imports


class Types(unittest.TestCase):
    def test_each_form_is_an_edge(self):
        for code in (
            "import Other = require('./pkg/');\nexport function f() { return Other.x; }\n",
            "import type Other = require(\"./pkg\");\nexport function f(a: Other.T) { return a; }\n",
            "export function f(): import('./pkg/').Other { return 1; }\n",
            "export type T = typeof import('./pkg');\nexport function f() { return 1; }\n",
            "export function f(a: Array<import('./pkg').Other>) { return a; }\n",
        ):
            for name in ("a.ts", "a.tsx"):
                with self.subTest(name=name, code=code):
                    graph, imports = scan(code, name)
                    self.assertEqual(graph["cycles"], [[name, "pkg/index.ts"]])
                    self.assertEqual(len(imports), 1)
                    self.assertIn(imports[0], ("./pkg", "./pkg/"))

    def test_other_names_are_not_edges(self):
        for code, seen in (
            ("import Other = require('pkg');\nexport function f() { return Other.x; }\n", ["pkg"]),
            ("import Other = Space.Inner;\nexport function f() { return Other.x; }\n", None),
            ("export function f(): import('pkg').Other { return 1; }\n", ["pkg"]),
            ("export async function f() { return await import('./pkg'); }\n", []),
            ("export function f() { return \"import('./pkg')\"; } // import('./pkg')\n", []),
        ):
            with self.subTest(code=code):
                graph, imports = scan(code)
                self.assertEqual(graph["cycles"], [])
                if seen is not None:
                    self.assertEqual(imports, seen)


if __name__ == "__main__":
    unittest.main()

# Purpose: Check that import types read by the parser's second attempt are edges of the module graph.
# Invariants: Standard library and the built CLI only. Package names never become edges.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr080_retry.py -v
"""Scan two modules joined by each TypeScript way to name another module."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"

CASES = """
export function f() { return original<typeof import('./pkg')>(); }
export function f() { return original<typeof import(/* note */ './pkg')>(); }
export function f() { return original<import('./pkg').Other[]>(); }
"""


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


class Retry(unittest.TestCase):
    def test_a_type_blanked_for_the_second_attempt_is_an_edge(self):
        for code in CASES.strip().split("\n"):
            for name in ("a.ts", "a.tsx"):
                with self.subTest(name=name, code=code):
                    graph, imports = scan(code, name)
                    self.assertEqual(graph["cycles"], [[name, "pkg/index.ts"]])
                    self.assertEqual(imports, ["./pkg"])

    def test_blanked_text_that_names_no_local_module_adds_no_edge(self):
        code = "export function f() { return original<typeof import(/* './pkg' */ 'pkg')>(); }\n"
        graph, imports = scan(code)
        self.assertEqual((graph["cycles"], imports), ([], ["pkg"]))


if __name__ == "__main__":
    unittest.main()

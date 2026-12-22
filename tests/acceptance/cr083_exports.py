# Purpose: Check exported TypeScript import assignments in the module graph.
# Invariants: Standard library and the built CLI only. Only local static imports close the cycle.
# Verify: python3 -I tests/acceptance/cr083_exports.py -v
"""Scan a module with two local dependencies that can each close a cycle."""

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
        (root / name).write_text(code + "\n")
        (root / "x.ts").write_text("import './a';\nexport function value() { return 1; }\n")
        (root / "pkg/index.ts").write_text("import '../a';\nexport const value = 2;\n")
        run = subprocess.run([CRAPY, ".", "--context", "--json"], cwd=root, capture_output=True, text=True)
    return run.returncode, json.loads(run.stdout)


class Exports(unittest.TestCase):
    def check_imports(self, code, name, imports, edges):
        status, report = scan(code, name)
        self.assertEqual((status, report["verdict"], report["errors"]), (0, "continue", []))
        file = next(file for file in report["files"] if file["path"] == name)
        self.assertEqual(file["imports"], imports)
        graph = report["modules"]
        self.assertEqual(graph["javascript_and_typescript"][name]["imports"], edges)
        self.assertEqual(graph["cycles"], [[name, *edges]] if edges else [])

    def test_exported_import_assignments_close_the_cycle(self):
        for name, code, source, path in (
            ("a.ts", "export import X = require('./x');", "./x", "x.ts"),
            ("a.tsx", 'export import Tools = require("./pkg")', "./pkg", "pkg/index.ts"),
            ("a.ts", "export /* public */ import Db = require(/* source */ './pkg/');", "./pkg/", "pkg/index.ts"),
        ):
            with self.subTest(name=name, code=code):
                self.check_imports(code, name, [source], [path])

    def test_two_exported_assignments_keep_both_edges(self):
        code = "export import X = require('./x');\nexport import Tools = require('./pkg');"
        self.check_imports(code, "a.ts", ["./pkg", "./x"], ["pkg/index.ts", "x.ts"])

    def test_exported_package_import_stays_out_of_the_local_graph(self):
        self.check_imports("export import Tools = require('pkg');", "a.ts", ["pkg"], [])

    def test_ordinary_reexports_still_close_the_cycle(self):
        for code, source, path in (
            ("export * from './x';", "./x", "x.ts"),
            ("export { value } from './pkg';", "./pkg", "pkg/index.ts"),
        ):
            with self.subTest(code=code):
                self.check_imports(code, "a.ts", [source], [path])

    def test_two_ordinary_reexports_share_one_cycle(self):
        code = "export * as X from './x';\nexport * as Tools from './pkg';"
        self.check_imports(code, "a.ts", ["./pkg", "./x"], ["pkg/index.ts", "x.ts"])

    def test_aliases_runtime_calls_and_text_create_no_edges(self):
        for code in (
            "export import X = Space.Inner;",
            "export const x = require('./x');",
            "export async function load() { return await import('./pkg'); }",
            "const s = \"export import X = require('./x');\"; // export import Y = require('./pkg');",
        ):
            with self.subTest(code=code):
                self.check_imports(code, "a.ts", [], [])

    def test_broken_assignments_and_unrelated_errors_stay_unverified(self):
        for code in (
            "export import X = require();",
            "export import X = require(path);",
            "export import X = require('./x', './pkg');",
            "export import X = require('./x';",
            "export import X = require('./x');\nconst broken = ;",
        ):
            with self.subTest(code=code):
                status, report = scan(code)
                self.assertEqual((status, report["verdict"]), (2, "unverified"))
                self.assertTrue(any("a.ts:" in error and "parser rejected" in error for error in report["errors"]), report["errors"])


if __name__ == "__main__":
    unittest.main()

# Purpose: Check warning limits, imports and file names in the report of a scan.
# Invariants: Standard library and the built CLI only.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr074_report.py -v
"""Scan small folders whose reports used to name the wrong limit, module or file."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"


def scan(files, *args):
    with tempfile.TemporaryDirectory() as folder:
        for name, text in files.items():
            path = os.path.join(os.fsencode(folder), os.fsencode(name))
            os.makedirs(os.path.dirname(path), exist_ok=True)
            Path(os.fsdecode(path)).write_text(text)
        run = subprocess.run([CRAPY, ".", "--json", *args], cwd=folder, capture_output=True, text=True)
    return run.returncode, json.loads(run.stdout)


class Reports(unittest.TestCase):
    def warning(self, lines, policy):
        body = "".join(f"  a({i});\n" for i in range(lines - 2))
        code, report = scan({"f.js": f"function f() {{\n{body}}}\n", "p.toml": policy}, "--config", "p.toml")
        self.assertEqual((code, report["errors"]), (0, []))
        return [(row["metric"], row["value"], row["limit"]) for row in report["warnings"]]

    def test_a_length_warning_reports_the_limit_that_was_set(self):
        self.assertEqual(self.warning(104, "[warn]\ncode_lines = 40\n"), [("code_lines", 104, 40)])
        self.assertEqual(self.warning(60, "[warn]\ncode_lines = 40\n"), [("code_lines", 60, 40)])
        self.assertEqual(self.warning(104, ""), [("code_lines", 104, 80)])
        self.assertEqual(self.warning(40, "[warn]\ncode_lines = 40\n"), [])

    def test_an_import_of_the_scanned_folder_reaches_its_index(self):
        for text in ("./", ".", "./index"):
            _, report = scan({"index.ts": "export { b } from './b';\nexport function a() { return 1; }\n",
                              "b.ts": f"import {{ a }} from '{text}';\nexport function b() {{ return a(); }}\n"}, "--context")
            self.assertEqual(report["modules"]["cycles"], [["b.ts", "index.ts"]], text)
        _, report = scan({"index.ts": "export function a() { return 1; }\n",
                          "x/b.ts": "import { a } from '..';\nexport function b() { return a(); }\n"}, "--context")
        self.assertEqual(report["modules"]["javascript_and_typescript"]["index.ts"]["fan_in"], 1)

    def test_a_computed_require_after_an_operator_protects_its_folder(self):
        for before, orphans in (("", []), ("-", []), ("a-", []), ("+", []), ("my$", ["rates/us.js"]), ("module.", [])):
            _, report = scan({"index.js": f"export function rate(name) {{ return {before}require('./rates/' + name); }}\n",
                              "rates/us.js": "module.exports = 2;\nfunction f() { return 1; }\n"}, "--context")
            self.assertEqual(report["modules"].get("possible_orphans", []), orphans, before)

    def test_a_name_that_is_not_text_is_an_error(self):
        try:
            code, report = scan({b"x\xff.js": "function a() { return 0; }\n", b"x\xfe.js": "function b() { return 0; }\n",
                                 "ok.js": "function c() { return 0; }\n"})
        except OSError:
            self.skipTest("this file system refuses names that are not UTF-8")
        self.assertEqual((code, report["verdict"], len(report["errors"])), (2, "unverified", 2))
        self.assertTrue(all("UTF-8" in error for error in report["errors"]), report["errors"])
        self.assertEqual([file["path"] for file in report["files"]], ["ok.js"])


if __name__ == "__main__":
    unittest.main()

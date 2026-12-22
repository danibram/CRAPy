# Purpose: Check that folder imports and computed imports reach the module Node.js would load.
# Invariants: Standard library and the built CLI only. Expected targets follow the Node.js and TypeScript rules.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr077_graph.py -v
"""Scan folders where a file and a folder share a name, and imports with extra parentheses."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"


def modules(files, folder="."):
    with tempfile.TemporaryDirectory() as root:
        for name, text in files.items():
            path = Path(root) / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        run = subprocess.run([CRAPY, folder, "--context", "--json"], cwd=root, capture_output=True, text=True)
    report = json.loads(run.stdout)
    assert not report["errors"], report["errors"]
    return report["modules"]


class Graph(unittest.TestCase):
    def target(self, importer, text):
        files = {"pkg.ts": "export function other() { return 1; }\n", "pkg/index.ts": "export function a() { return 1; }\n",
                 "pkg/deep/c.ts": "export function c() { return 1; }\n"}
        files[importer] = f"import '{text}';\nexport function user() {{ return 2; }}\n"
        return modules(files)["javascript_and_typescript"][importer]["imports"]

    def test_a_folder_import_reaches_the_index_and_not_the_file_beside_it(self):
        for importer, text, target in (
            ("pkg/b.ts", ".", "pkg/index.ts"), ("pkg/b.ts", "./", "pkg/index.ts"), ("pkg/deep/d.ts", "..", "pkg/index.ts"),
            ("pkg/deep/d.ts", "../", "pkg/index.ts"), ("a.ts", "./pkg/", "pkg/index.ts"), ("pkg/b.ts", "../pkg/", "pkg/index.ts"),
            ("pkg/b.ts", "./.", "pkg/index.ts"), ("a.ts", "./pkg", "pkg.ts"), ("pkg/b.ts", "../pkg", "pkg.ts"), ("a.ts", "./pkg/index", "pkg/index.ts"),
        ):
            self.assertEqual(self.target(importer, text), [target], (importer, text))

    def test_scanning_the_parent_folder_keeps_the_cycle(self):
        files = {"pkg.ts": "export function other() { return 1; }\n",
                 "pkg/index.ts": "export { b } from './b';\nexport function a() { return 1; }\n",
                 "pkg/b.ts": "import { a } from './';\nexport function b() { return a(); }\n"}
        self.assertEqual(modules(files, "pkg")["cycles"], [["b.ts", "index.ts"]])
        self.assertEqual(modules(files)["cycles"], [["pkg/b.ts", "pkg/index.ts"]])

    def test_parentheses_do_not_hide_the_folder_of_a_computed_import(self):
        for argument, orphans in (("'../rates/' + name", []), ("('../rates/' + name)", []), ("/* a */ (('../rates/') + name)", []),
                                  ("(`../rates/${name}`)", []), ("('../other/' + name)", ["rates/yen.js"])):
            found = modules({"ui/index.js": f"export function load(name) {{ return require({argument}); }}\n",
                             "rates/yen.js": "module.exports = function rate() { return 1; };\n"})
            self.assertEqual(found.get("possible_orphans", []), orphans, argument)


if __name__ == "__main__":
    unittest.main()

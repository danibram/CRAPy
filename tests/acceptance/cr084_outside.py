# Purpose: Keep orphan results when a computed path leaves the repository.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr084_outside.py -v
"""Check how a loader outside the scanned folder affects the orphan list."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"
GIT = ["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "core.hooksPath=/dev/null", "-c", "protocol.file.allow=always"]


class Repository(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name).resolve() / "work"
        self.root.mkdir()
        self.git("init", "-q")

    def write(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        return path

    def git(self, *args, cwd=None):
        subprocess.run([*GIT, *args], cwd=cwd or self.root, check=True, capture_output=True)

    def commit(self):
        self.git("add", ".")
        self.git("commit", "-qm", "base")

    def crapy(self, *args, **options):
        return subprocess.run([CRAPY, *args], cwd=self.root, capture_output=True, text=True, **options)

    def report(self, *args):
        run = self.crapy(*args, "--json")
        return run.returncode, json.loads(run.stdout)


class Outside(Repository):
    def setUp(self):
        super().setUp()
        self.write("src/lonely-widget.ts", "export function widget() { return 1; }\n")
        self.write("src/plugins/calendar.js", "export function today() { return 1; }\n")
        self.write("src/lang/greeting.js", "export function hello() { return 1; }\n")
        self.commit()

    def scan(self, call, folder="."):
        self.write("loader/read.js", (
            f"function load(name) {{ return {call}; }}\n"
            "function translate(key) { return require('../src/lang/' + key); }\n"
        ))
        return self.report(folder, "--diff", "--context")

    def orphans(self, call, folder="."):
        code, change = self.scan(call, folder)
        self.assertEqual((code, change["errors"]), (0, []))
        return change["candidate"]["modules"].get("possible_orphans")

    def test_external_prefix_leaves_local_results_intact(self):
        for call in (
            'require(("../../plugins/") + name)',
            "import('../../../shared/' + name)",
            "import(`../cache/../../plugins/${name}.js`)",
        ):
            with self.subTest(call=call):
                self.assertEqual(self.orphans(call), ["src/lonely-widget.ts", "src/plugins/calendar.js"])

    def test_partial_scan_keeps_paths_relative_to_the_selection(self):
        call = "require(((/* shared */ '../../src/plugins/')) + name)"
        self.assertEqual(self.orphans(call, "src"), ["lonely-widget.ts", "plugins/calendar.js"])

    def test_local_prefix_protects_only_its_directory(self):
        for call in (
            "require(('../src/plugins/') + name)",
            "import(`../src/lang/../plugins/${name}.js`)",
        ):
            with self.subTest(call=call):
                self.assertEqual(self.orphans(call, "src"), ["lonely-widget.ts"])

    def test_reaching_the_repository_root_protects_every_module(self):
        self.assertIsNone(self.orphans("require(('../') + name)"))

    def test_invalid_loader_is_rejected(self):
        code, change = self.scan("import(('../../plugins/') + )")
        self.assertEqual((code, change["verdict"]), (2, "unverified"))
        self.assertRegex(" ".join(change["candidate"]["errors"]), r"loader/read\.js: .*parser rejected")


if __name__ == "__main__":
    unittest.main()

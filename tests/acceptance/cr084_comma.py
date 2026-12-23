# Purpose: Check which directory a comma expression in a module call protects.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr084_comma.py -v
"""Distinguish a comma inside the first argument from a second argument."""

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


class Comma(Repository):
    def setUp(self):
        super().setUp()
        self.write("src/lonely-widget.ts", "export function widget() { return 1; }\n")
        self.write("src/lang/labels.js", "export function labels() { return []; }\n")
        self.write("other/spare.js", "export function spare() { return 0; }\n")
        self.commit()

    def scan(self, call):
        self.write("src/loader.js", f"function load(name) {{ return {call}; }}\n")
        return self.report(".", "--diff", "--context")

    def orphans(self, call):
        code, change = self.scan(call)
        self.assertEqual((code, change["errors"]), (0, []))
        return change["candidate"]["modules"].get("possible_orphans")

    def test_comma_expression_uses_the_callers_directory(self):
        for call in (
            'require(("x", name))',
            "import(('./lang/', name))",
            "require(((('./lang/')) /* discard */, name))",
            "import((('first', 'second', name)), { with: { type: 'json' } })",
        ):
            with self.subTest(call=call):
                self.assertEqual(self.orphans(call), ["other/spare.js"])

    def test_static_first_argument_leaves_siblings_visible(self):
        for call in (
            "require((('./missing')))",
            "import(('./data.json'), { with: { type: 'json' } })",
            "import((('./data.json')) /* options */, {})",
        ):
            with self.subTest(call=call):
                self.assertEqual(self.orphans(call), [
                    "other/spare.js", "src/lang/labels.js", "src/lonely-widget.ts",
                ])

    def test_computed_arguments_keep_their_scope(self):
        for call, expected in (
            ("require(name)", ["other/spare.js"]),
            ("import((name), {})", ["other/spare.js"]),
            ("require(('./lang/') + name)", ["other/spare.js", "src/lonely-widget.ts"]),
        ):
            with self.subTest(call=call):
                self.assertEqual(self.orphans(call), expected)

    def test_missing_operand_is_rejected(self):
        code, change = self.scan("require(('x', ))")
        self.assertEqual((code, change["verdict"]), (2, "unverified"))
        self.assertRegex(" ".join(change["candidate"]["errors"]), r"src/loader\.js: .*parser rejected")


if __name__ == "__main__":
    unittest.main()

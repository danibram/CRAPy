# Purpose: Check that an absolute computed path inside the repository protects the modules it can load.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr086_absolute.py -v
"""Load modules through a computed absolute path."""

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


class Absolute(Repository):
    def orphans(self, prefix):
        self.write("src/banana.js", "export function banana() { return 1; }\n")
        self.write("lang/papaya.js", "export function papaya() { return 1; }\n")
        self.write("src/loader.js", "function load(name) { return require('%s' + name); }\n" % prefix)
        _, report = self.report(".", "--context")
        return report["modules"].get("possible_orphans", [])

    def test_a_folder_inside_the_repository_is_protected(self):
        self.assertEqual(self.orphans(f"{self.root}/lang/"), ["src/banana.js"])

    def test_the_repository_root_protects_every_module(self):
        self.assertEqual(self.orphans(f"{self.root}/"), [])

    def test_another_spelling_of_the_repository_protects_the_same_folder(self):
        alias = self.root.parent / "alias"
        alias.symlink_to(self.root)
        self.assertEqual(self.orphans(f"{alias}/lang/"), ["src/banana.js"])

    def test_a_folder_outside_the_repository_protects_nothing(self):
        self.assertEqual(self.orphans("/usr/share/"), ["lang/papaya.js", "src/banana.js"])
        self.assertEqual(self.orphans(f"{self.root}-other/lang/"), ["lang/papaya.js", "src/banana.js"])

    def test_a_relative_folder_is_still_protected(self):
        self.assertEqual(self.orphans("../lang/"), ["src/banana.js"])


if __name__ == "__main__":
    unittest.main()

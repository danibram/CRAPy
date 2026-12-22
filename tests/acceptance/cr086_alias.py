# Purpose: Check that a coverage path through a chain of links names the file the base had.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr086_alias.py -v
"""Read base coverage whose path goes through a link that changed later."""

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


class Alias(Repository):
    def setUp(self):
        super().setUp()
        self.write("old/f.js", "function f() { return 1; }\n")
        self.write("src/f.js", "function g() { return 2; }\n")
        (self.root / "alias").symlink_to("old")
        (self.root / "far").symlink_to("alias")
        self.commit()

    def replace_old_with_a_link(self):
        (self.root / "old").rename(self.root.parent / "saved")
        (self.root / "old").symlink_to("src")

    def compare(self, *names):
        records = [f"SF:{self.root}/{name}\nDA:1,1\nend_of_record\n" for name in names]
        self.write("../base.info", "".join(records))
        code, report = self.report(".", "--diff", "--ratchet", "--base-coverage", "../base.info")
        return code, report["errors"]

    def test_a_link_to_a_folder_that_became_a_link(self):
        self.replace_old_with_a_link()
        for name in ("old/f.js", "alias/f.js", "far/f.js"):
            with self.subTest(name=name):
                self.assertEqual(self.compare(name, "src/f.js"), (0, []))

    def test_an_unchanged_link(self):
        for name in ("alias/f.js", "far/f.js"):
            with self.subTest(name=name):
                self.assertEqual(self.compare(name, "src/f.js"), (0, []))

    def test_two_spellings_of_one_file_are_still_duplicates(self):
        code, errors = self.compare("alias/f.js", "old/f.js")
        self.assertEqual(code, 2)
        self.assertIn("Multiple coverage paths", " ".join(errors))

    def test_a_loop_of_links_ends(self):
        (self.root / "loop").symlink_to("pool")
        (self.root / "pool").symlink_to("loop")
        self.assertIn(self.compare("loop/f.js", "src/f.js")[0], (0, 2))


if __name__ == "__main__":
    unittest.main()

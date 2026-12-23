# Purpose: Check that a linked ignore file can expose a .git folder without HEAD like a regular one.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr086_rules.py -v
"""Select a .git folder without HEAD through ignore rules."""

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


RULES = "*\n!*/\n!*.ts\n"


class Rules(Repository):
    def setUp(self):
        super().setUp()
        self.write("widget.ts", "export function widget() {}\n")
        self.commit()
        self.write("src/test/.git/hidden.ts", "function hidden() {}\n")

    def check_unsafe(self):
        code, report = self.report(".", "--diff", "--ratchet")
        self.assertEqual(code, 2, report["errors"])
        self.assertIn("Unsafe snapshot path", " ".join(report["errors"]))

    def test_a_regular_rule_file(self):
        self.write(".ignore", RULES)
        self.check_unsafe()

    def test_a_linked_rule_file(self):
        for name in (".ignore", ".gitignore"):
            for folder in ("", "src", "src/test"):
                with self.subTest(name=name, folder=folder):
                    target = self.write("rules.txt", RULES)
                    link = self.root / folder / name
                    link.symlink_to(os.path.relpath(target, link.parent))
                    try:
                        self.check_unsafe()
                    finally:
                        link.unlink()


if __name__ == "__main__":
    unittest.main()

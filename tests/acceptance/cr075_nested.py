# Purpose: Check that a nested repository never changes the result of its parent.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr075_nested.py -v
"""Compare a repository that holds another one."""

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


class Nested(Repository):
    def nested(self, name="nested"):
        folder = self.root / name
        folder.mkdir()
        self.git("init", "-q", cwd=folder)
        return folder

    def test_the_rules_of_a_nested_repository_do_not_matter(self):
        self.write("f.js", "function f() { return 1; }\n")
        self.commit()
        folder = self.nested()
        for rules in ("*\n!*/\n!*.js\n", "!.git\n", "!*\n"):
            (folder / ".gitignore").write_text(rules)
            (folder / "g.js").write_text("function g(x) { if (x) { return 1; } else { return 1; } }\n")
            code, change = self.report(".", "--diff", "--ratchet")
            self.assertEqual((code, change["errors"]), (0, []), rules)
            self.assertEqual([file["path"] for file in change["candidate"]["files"]], ["f.js"])

    def test_a_nested_repository_does_not_hide_an_orphan(self):
        self.write("lonely-widget.ts", "export function widget() { return 1; }\n")
        self.commit()

        def orphans():
            return self.report(".", "--diff", "--context")[1]["candidate"]["modules"].get("possible_orphans")

        self.assertEqual(orphans(), ["lonely-widget.ts"])
        (self.nested() / "notes.txt").write_text("lonely-widget\n")
        self.assertEqual(orphans(), ["lonely-widget.ts"])
        self.write("notes.txt", "lonely-widget\n")
        self.assertIsNone(orphans())


if __name__ == "__main__":
    unittest.main()

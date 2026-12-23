# Purpose: Check that --diff works when the ignore rules list the allowed files.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr080_allowlist.py -v
"""Compare repositories whose rules ignore everything first."""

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


class Allowlist(Repository):
    def test_a_list_of_allowed_files_never_opens_the_repository_folder(self):
        self.write("src/lonely-widget.ts", "export function widget() { return 1; }\n")
        self.commit()
        for place in (".gitignore", ".ignore"):
            for rules in ("*\n!*/\n!*.ts\n", "/*\n!/src\n!.git\n", "*\n!**\n"):
                path = self.write(place, rules)
                (self.root / ".git/hidden.ts").write_text("export function hidden(x) { if (x) { return 1; } else { return 1; } }\n")
                with self.subTest(place=place, rules=rules):
                    code, change = self.report(".", "--diff", "--ratchet", "--context")
                    self.assertEqual((code, change["errors"]), (0, []), (place, rules))
                    self.assertEqual([file["path"] for file in change["candidate"]["files"]], ["src/lonely-widget.ts"])
                    self.assertEqual(change["candidate"]["modules"]["possible_orphans"], ["src/lonely-widget.ts"])
                    code, change = self.report("src", "--diff", "--context")
                    self.assertEqual((code, change["candidate"]["modules"].get("possible_orphans")), (0, ["lonely-widget.ts"]), (place, rules))
                path.unlink()

    def test_ignored_files_stay_out(self):
        self.write("src/a.ts", "export function a() { return 1; }\n")
        self.commit()
        self.write(".gitignore", "*\n!*/\n!a.ts\n")
        self.write("src/b.ts", "export function b() { return 1; }\n")
        code, change = self.report(".", "--diff")
        self.assertEqual((code, [file["path"] for file in change["candidate"]["files"]]), (0, ["src/a.ts"]))


if __name__ == "__main__":
    unittest.main()

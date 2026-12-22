# Purpose: Skip uninitialized submodules in both walks for --diff --context.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr084_gitlinks.py -v
"""Compare the parent repository with files under a Git index entry of mode 160000."""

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


BAD = "function choose(x) { if (x) { return 1; } else { return 1; } }\n"
MODULE = "src/lonely-widget.ts"


class Gitlinks(Repository):
    def setUp(self):
        super().setUp()
        self.write(MODULE, "export function widget() { return 1; }\n")
        self.commit()

    def link(self, path, staged=False):
        (self.root / path).mkdir(parents=True)
        self.write(".gitmodules", f'[submodule "library"]\n\tpath = {path}\n\turl = ../library\n')
        self.git("add", ".gitmodules")
        head = subprocess.check_output([*GIT, "rev-parse", "HEAD"], cwd=self.root, text=True).strip()
        self.git("update-index", "--add", "--cacheinfo", f"160000,{head},{path}")
        if not staged:
            self.git("commit", "-qm", "link")
        status = subprocess.check_output([*GIT, "submodule", "status"], cwd=self.root, text=True)
        self.assertTrue(status.startswith(f"-{head} {path}"), status)
        self.assertFalse((self.root / path / ".git").exists())

    def compare(self, folder="."):
        return self.report(folder, "--diff", "--context", "--ratchet")

    def test_submodule_cannot_add_a_violation(self):
        self.link("sub")
        self.write("sub/lib/choose.js", BAD)
        code, change = self.compare()
        self.assertEqual(change["errors"], [])
        paths = [file["path"] for file in change["candidate"]["files"]]
        self.assertEqual((code, change["verdict"], paths), (0, "continue", [MODULE]))

    def test_submodule_mentions_do_not_hide_parent_exports(self):
        self.link("third party/ui")
        self.write("third party/ui/notes.txt", "lonely-widget\n")
        for folder, expected in ((".", MODULE), ("src", "lonely-widget.ts")):
            with self.subTest(folder=folder):
                code, change = self.compare(folder)
                self.assertEqual((code, change["errors"]), (0, []))
                self.assertEqual(change["candidate"]["modules"].get("possible_orphans"), [expected])

    def test_staged_gitlink_inside_the_selection_hides_invalid_source(self):
        self.link("src/deps/lib", staged=True)
        self.write("src/deps/lib/broken.js", "function broken( {\n")
        code, change = self.compare("src")
        self.assertEqual((code, change["errors"]), (0, []))
        self.assertEqual([file["path"] for file in change["candidate"]["files"]], ["lonely-widget.ts"])

    def test_nested_repository_stays_out(self):
        self.git("init", "-q", "nested")
        self.write("nested/choose.js", BAD)
        self.write("nested/notes.txt", "lonely-widget\n")
        code, change = self.compare()
        self.assertEqual((code, change["errors"]), (0, []))
        self.assertEqual(change["candidate"]["modules"]["possible_orphans"], [MODULE])

    def test_gitmodules_alone_does_not_hide_ordinary_files(self):
        self.write(".gitmodules", '[submodule "library"]\n\tpath = sub\n\turl = ../library\n')
        self.commit()
        self.write("sub/choose.js", BAD)
        self.write("sub/notes.txt", "lonely-widget\n")
        code, change = self.compare()
        self.assertEqual((code, change["verdict"], change["errors"]), (1, "review", []))
        self.assertNotIn("possible_orphans", change["candidate"]["modules"])

    def test_invalid_source_beside_a_gitlink_is_rejected(self):
        self.link("src/lib")
        self.write("src/lib-extra/broken.js", "function broken( {\n")
        code, change = self.compare()
        self.assertEqual((code, change["verdict"]), (2, "unverified"))
        self.assertRegex(" ".join(change["candidate"]["errors"]), r"src/lib-extra/broken\.js: .*parser rejected")


if __name__ == "__main__":
    unittest.main()

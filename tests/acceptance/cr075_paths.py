# Purpose: Check coverage paths through links and the file names in coverage errors.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr075_paths.py -v
"""Compare with coverage reports whose paths need care."""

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


F = "function f() { return 1; }\n"


class Paths(Repository):
    def lcov(self, name, *files):
        return str(self.write(name, "".join(f"SF:{file}\nDA:1,1\nend_of_record\n" for file in files)))

    def test_a_file_replaced_by_a_link_keeps_its_base_coverage(self):
        self.write("old.js", F)
        self.write("keep.js", F.replace("f(", "keep("))
        self.commit()
        alias = self.root.parent / "alias"
        alias.symlink_to(self.root)
        for prefix in (alias, self.root):
            report = self.lcov("base.info", f"{prefix}/old.js", f"{prefix}/keep.js")
            old = self.root / "old.js"
            old.unlink()
            old.symlink_to("keep.js")
            code, change = self.report(".", "--diff", "--ratchet", "--base-coverage", report)
            self.assertEqual((code, change["errors"]), (0, []))

    def test_an_error_names_the_file_people_know(self):
        self.write("src/f.js", F)
        self.commit()
        twice = self.lcov("twice.info", "src/f.js", self.root / "src/f.js")
        once = self.lcov("once.info", "src/f.js")
        again = self.lcov("again.info", "src/f.js")
        for args in (["--coverage", twice], ["--base-coverage", twice], ["--coverage", once, "--coverage", again]):
            seen = {json.dumps(self.report("src", "--diff", *args)[1]["errors"]) for _ in range(2)}
            self.assertEqual(len(seen), 1, args)
            self.assertIn("f.js", next(iter(seen)))
            for private in ("/candidate/", "/base/", ".tmp"):
                self.assertNotIn(private, next(iter(seen)))


if __name__ == "__main__":
    unittest.main()

# Purpose: Check that --diff reads a coverage path the way a normal scan does, however it is written.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr080_coverage.py -v
"""Compare with reports that name one file in several ways."""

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


class Spellings(Repository):
    def setUp(self):
        super().setUp()
        self.write("src/f.js", F)
        self.write("src/g.js", F.replace("f(", "g("))
        self.write("policy.toml", "max_crap = 1\n")
        self.commit()
        (self.root / "alias").symlink_to("src")
        root = self.root
        self.names = ["src/f.js", f"{root}/src/f.js", f"{root}/src/../src/f.js", f"{root}/./src/f.js", f"{root}//src/f.js", f"{root}/alias/f.js", f"{root}/alias/../src/f.js"]

    def lcov(self, name, file, hits, other=""):
        return str(self.write(name, f"SF:{file}\nDA:1,{hits}\nend_of_record\n{other}"))

    def scores(self, report):
        return {f["name"]: f["crap"] for file in report["files"] for f in file["functions"]}

    def test_every_spelling_reaches_the_file(self):
        for name in self.names:
            for hits, score in ((1, 1.0), (0, 2.0)):
                now = self.lcov("now.info", name, hits)
                base = self.lcov("base.info", name, 1)
                with self.subTest(name=name, hits=hits, scan="plain"):
                    _, plain = self.report("src", "--coverage", now, "--config", "policy.toml")
                    self.assertEqual(self.scores(plain)["f"], score)
                with self.subTest(name=name, hits=hits, scan="diff"):
                    _, change = self.report("src", "--diff", "--config", "policy.toml", "--coverage", now, "--base-coverage", base)
                    self.assertEqual(self.scores(change["candidate"])["f"], score)

    def test_two_reports_for_one_file_are_an_error(self):
        first = self.lcov("first.info", "src/f.js", 1)
        for name in self.names:
            # The second file makes the report useful even if its first path is lost.
            second = self.lcov("second.info", name, 0, "SF:src/g.js\nDA:1,1\nend_of_record\n")
            for args in (["--coverage", first, "--coverage", second], ["--base-coverage", first, "--base-coverage", second]):
                with self.subTest(name=name, side=args[0]):
                    code, change = self.report(".", "--diff", "--ratchet", "--config", "policy.toml", *args)
                    self.assertEqual(code, 2)
                    self.assertRegex(str(change["errors"]), "Multiple coverage .*f\\.js")

    def test_a_folder_replaced_by_a_link_keeps_its_base_coverage(self):
        self.write("old/f.js", F.replace("f(", "old("))
        self.commit()
        both = str(self.write("base.info", "".join(f"SF:{self.root}/{name}\nDA:1,1\nend_of_record\n" for name in ("old/f.js", "src/f.js"))))
        (self.root / "old/f.js").unlink()
        (self.root / "old").rmdir()
        (self.root / "old").symlink_to("src")
        code, change = self.report(".", "--diff", "--ratchet", "--base-coverage", both)
        self.assertEqual((code, change["errors"]), (0, []))


if __name__ == "__main__":
    unittest.main()

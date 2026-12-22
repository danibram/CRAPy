# Purpose: Check that a comparison reads coverage exactly as a plain scan does.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr073_coverage.py -v
"""Compare coverage under --diff with a plain scan of the same folder."""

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


F = "function f(x) { return x ? 1 : 0; }\n"


def lcov(path, hits):
    return f"SF:{path}\nDA:1,{hits}\nend_of_record\n"


def crap(report):
    return {file["path"]: file["functions"][0].get("crap") for file in report["files"]}


class Coverage(Repository):
    def same(self, folder, coverage, base):
        """The candidate of a comparison reads coverage exactly as a plain scan does."""
        code, plain = self.report(folder, "--coverage", coverage)
        self.assertEqual((code, plain["errors"]), (0, []))
        code, change = self.report(folder, "--diff", "--ratchet", "--coverage", coverage, "--base-coverage", base)
        self.assertEqual((code, change["errors"]), (0, []))
        self.assertEqual(crap(change["candidate"]), crap(plain))
        self.assertNotIn(None, crap(plain).values())

    def test_paths_from_the_repository_root_and_absolute_paths_match(self):
        source = self.write("src/f.js", F)
        self.commit()
        for name, path in (("root", "src/f.js"), ("absolute", source), ("short", "f.js")):
            for side in ("base", "now"):
                self.write(f"{name}-{side}.info", lcov(path, 1))
            self.same("src", f"{name}-now.info", f"{name}-base.info")
            self.same(".", f"{name}-now.info", f"{name}-base.info")

    def test_go_module_paths_match(self):
        self.write("go.mod", "module example.com/thing\n")
        self.write("pkg/a.go", "package pkg\nfunc Probe(n int) int {\n\tn++\n\treturn n\n}\n")
        self.commit()
        for side in ("base", "now"):
            self.write(side + ".out", "mode: set\nexample.com/thing/pkg/a.go:2.23,4.10 2 1\n")
        self.same("pkg", "now.out", "base.out")
        self.same(".", "now.out", "base.out")

    def test_a_folder_called_like_the_snapshot_lends_no_coverage(self):
        self.write("policy.toml", "max_crap = 3\n")
        for folder in ("src", "candidate", "base"):
            self.write(folder + "/f.js", F)
        self.commit()
        self.write("base.info", lcov("src/f.js", 1))
        self.write("now.info", lcov("src/f.js", 0) + lcov("candidate/f.js", 1) + lcov("base/f.js", 1))
        code, change = self.report("src", "--config", "policy.toml", "--diff", "--coverage", "now.info", "--base-coverage", "base.info")
        self.assertEqual((code, crap(change["candidate"])), (1, {"f.js": 6.0}))

    def test_a_deleted_file_keeps_its_base_coverage(self):
        self.write("src/f.js", F)
        self.write("src/old.js", F.replace("f(", "old("))
        self.commit()
        (self.root / "src/old.js").unlink()
        self.write("base.info", lcov("src/f.js", 1) + lcov("src/old.js", 1))
        self.write("now.info", lcov("src/f.js", 1))
        self.same("src", "now.info", "base.info")

    def test_one_file_cannot_cover_both_sides_under_two_names(self):
        self.write("f.js", F)
        self.commit()
        report = self.write("now.info", lcov("f.js", 1))
        os.link(report, self.root / "hard.info")
        os.symlink(report, self.root / "soft.info")
        for name in ("now.info", "hard.info", "soft.info"):
            code, change = self.report(".", "--diff", "--coverage", "now.info", "--base-coverage", name)
            self.assertEqual(code, 2, name)
            self.assertIn("both --coverage and --base-coverage", change["errors"][0])


if __name__ == "__main__":
    unittest.main()

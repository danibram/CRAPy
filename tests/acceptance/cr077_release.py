# Purpose: Check the pull request comment and the Homebrew formula check before a release.
# Invariants: Standard library only. No network and no build.
# Verify: python3 -I tests/acceptance/cr077_release.py -v
"""Run the comment script and the formula check on inputs a maintainer will meet."""

import importlib.util
import json
import re
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]


def load(path):
    spec = importlib.util.spec_from_file_location(path.stem, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class Comment(unittest.TestCase):
    def setUp(self):
        self.comment = load(ROOT / ".github/scripts/comment.py")

    def pair(self, before, after):
        old, _ = self.comment.snapshot(before, Path("src"), "a" * 40)
        new, names = self.comment.snapshot(after, Path("src"), "b" * 40)
        body = f"report\n{self.comment.STATE}{json.dumps([new, old])} -->"
        self.assertEqual(self.comment.read_state(body), (new, old))
        return "\n".join(map(str, self.comment.comparison(old, new, names, "https://github.com/o/r")))

    def test_a_scan_that_never_ran_has_no_warning_count(self):
        measured = {"verdict": "continue", "warnings": [{}], "files": []}
        failed = {"verdict": "unverified", "errors": ["Invalid policy"]}
        for before, after in ((measured, failed), (failed, measured)):
            self.assertNotIn("Warnings", self.pair(before, after))
        self.assertIn("Warnings **1 → 0**", self.pair(measured, measured | {"warnings": []}))


class Recipes(unittest.TestCase):
    def test_a_single_comment_runs_one_job_at_a_time(self):
        guide = (ROOT / "docs/action.md").read_text()
        blocks = [block for block in re.findall(r"```yaml\n(.*?)```", guide, re.S) if "concurrency:" in block]
        self.assertEqual(len(blocks), 1)
        self.assertRegex(blocks[0], r"group: \S*.*github\.event\.pull_request\.number")
        self.assertIn("cancel-in-progress: true", blocks[0])

    def test_the_demo_measures_the_commit_it_names(self):
        jobs = (ROOT / ".github/workflows/demo.yml").read_text().split("\n  refresh:")[0]
        self.assertIn("ref: ${{ github.event.pull_request.head.sha }}", jobs)


class Homebrew(unittest.TestCase):
    def setUp(self):
        self.check = load(ROOT / "tests/acceptance/homebrew.py").verify_formula
        formula = (ROOT / "research/homebrew-0.2.1.rb").read_text()
        self.next = formula.replace("0.2.1", "99.0.0")
        for n, digest in enumerate(re.findall(r'sha256 "(\w+)"', formula), 1):
            self.next = self.next.replace(digest, f"{n:064x}")

    def rejects(self, text):
        self.assertNotEqual(text, self.next)
        with self.assertRaises(ValueError):
            self.check(text)

    def test_the_next_formula_passes_and_every_mistake_fails(self):
        self.check(self.next)
        published = (ROOT / "research/homebrew-0.2.1.rb").read_text()
        self.rejects(published.replace("0.2.1", "99.0.0"))
        one = re.search(r'sha256 "(\w+)"', published)[1]
        self.rejects(self.next.replace(f"{1:064x}", one))
        self.rejects(self.next.replace(', "cargo-crapy"', ""))
        self.rejects(self.next.replace('"crapy", ', ""))
        self.rejects(self.next.replace('license "MIT"', 'license "GPL-3.0"'))
        self.rejects(re.sub(r"  test do.*?  end\n", "", self.next, flags=re.S))

    def test_the_older_check_also_survives_the_next_formula(self):
        older = load(ROOT / "tests/acceptance/cr074_ci.py")
        read = Path.read_text

        def next_formula(path, *args, **options):
            return self.next if path.name == "crapy.rb" else read(path, *args, **options)

        with patch.object(Path, "read_text", next_formula):
            older.Recipes("test_the_formula_check_accepts_the_next_release_and_rejects_a_mixed_one").debug()


if __name__ == "__main__":
    unittest.main()

# Purpose: Check that the pull request comment and the formula check describe what really happens.
# Invariants: Standard library only. No network and no build.
# Verify: python3 -I tests/acceptance/cr080_release.py -v
"""Render an import cycle and give the formula check archives for the wrong machine."""

import importlib.util
import re
import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]


def load(path):
    spec = importlib.util.spec_from_file_location(path.stem, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class Comment(unittest.TestCase):
    def line(self, members):
        comment = load(ROOT / ".github/scripts/comment.py")
        report = {"verdict": "continue", "files": [], "modules": {"cycles": [members]}}
        body = comment.render(report, Path("src"), "org/repo", "abcdef0", "1")
        return next(line for line in body.split("\n") if "**Import cycle**" in line)

    def test_a_cycle_lists_its_modules_without_inventing_a_direction(self):
        line = self.line(["a.js", "b.js", "c.js"])
        self.assertNotIn("→", line)
        for name in ("a.js", "b.js", "c.js"):
            self.assertIn(name, line)

    def test_a_long_cycle_says_how_many_modules_it_has(self):
        line = self.line([f"m{n:02}.js" for n in range(30)])
        self.assertIn("30", line)
        self.assertLess(len(line), 400)


class Homebrew(unittest.TestCase):
    def setUp(self):
        self.homebrew = load(ROOT / "tests/acceptance/homebrew.py")
        self.published = (ROOT / "research/homebrew-0.2.1.rb").read_text()

    def swap(self, text, one, other):
        return text.replace(one, "@@").replace(other, one).replace("@@", other)

    def test_each_machine_gets_its_own_archive(self):
        for text in (self.published, self.homebrew.next_formula(self.published)):
            self.homebrew.verify_formula(text)
            for one, other in (("on_arm", "on_intel"), ("on_macos", "on_linux")):
                with self.assertRaises(ValueError):
                    self.homebrew.verify_formula(self.swap(text, one, other))
            first, second = re.findall(r'^\s*url .*$', text, re.M)[:2]
            with self.assertRaises(ValueError):
                self.homebrew.verify_formula(self.swap(text, first.strip(), second.strip()))


if __name__ == "__main__":
    unittest.main()

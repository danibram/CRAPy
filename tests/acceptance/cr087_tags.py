# Purpose: Check that a template tag with a nested generic type counts as a call.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr087_tags.py -v
"""Measure tags whose type arguments end in two or more closing brackets."""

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


TYPES = ("Array<Row>", "Map<string, Row>", "Array<{ id: number }>", "Array<Row[]>", "Array<Array<Row>>", "Array<Row | null>", "a.List<Row>", "Row, Array<Row>", "Array<'x'>", "Array<typeof import('./m')>")


class Tags(Repository):
    def functions(self, codes, extension):
        for index, code in enumerate(codes):
            self.write(f"{extension}/f{index:02}.{extension}", f"function t(x) {{ {code} }}\n")
        run = subprocess.run([CRAPY, ".", "--json"], cwd=self.root / extension, capture_output=True, text=True)
        report = json.loads(run.stdout)
        self.assertEqual(report["errors"], [])
        return [file["functions"][0] for file in report["files"]]

    def test_the_tag_is_one_call(self):
        for extension in ("ts", "tsx"):
            codes = [f"return sql<{text}>`a ${{x}}`;" for text in TYPES]
            for text, function in zip(TYPES, self.functions(codes, extension), strict=True):
                with self.subTest(text=text, extension=extension):
                    self.assertEqual((function["calls"], function["fan_out"]), (1, 1))

    def test_a_space_between_the_brackets_changes_nothing(self):
        codes = [f"if (x) {{ return sql<{text}>`a`; }} else {{ return sql<{text}{' ' if text.endswith('>') else ''}>`a`; }}" for text in TYPES]
        for text, function in zip(TYPES, self.functions(codes, "ts"), strict=True):
            with self.subTest(text=text):
                self.assertEqual((function["calls"], function["identical_branches"]), (2, 1))

    def test_a_shift_before_a_template_is_not_a_tag(self):
        for function in self.functions(["return x >> `1`;", "return (x < y) > `1`;", "return x >>> `1`;"], "ts"):
            self.assertEqual(function["calls"], 0)


if __name__ == "__main__":
    unittest.main()

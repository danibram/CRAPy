# Purpose: Check that --ratchet sees lost coverage in functions that share a name or have none.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr075_untouched.py -v
"""Lose coverage in callbacks that nobody edited."""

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


class Untouched(Repository):
    def ratchet(self, before, after, change=None, code=None):
        self.write("a.ts", code or "call(() => 1);\ncall(() => 2);\ncall(() => 1);\n")
        self.write("policy.toml", "max_crap = 1\n")
        self.commit()
        lines = before if isinstance(before, dict) else {n: before for n in (1, 2, 3)}
        moved = after if isinstance(after, dict) else {n: after for n in (1, 2, 3)}
        for name, hits in (("base.info", lines), ("now.info", moved)):
            self.write(name, "SF:a.ts\n" + "".join(f"DA:{n},{h}\n" for n, h in hits.items()) + "end_of_record\n")
        if change:
            self.write("a.ts", change)
        code, report = self.report(".", "--diff", "--ratchet", "--config", "policy.toml", "--coverage", "now.info", "--base-coverage", "base.info")
        self.assertEqual(report["errors"], [])
        return code, sorted((row["line"], row["before"], row["after"]) for row in report["comparison"]["changes"] if row["metric"] == "crap" and row["worsened"])

    def test_callbacks_without_a_name_lose_coverage(self):
        self.assertEqual(self.ratchet(1, 0), (1, [(1, 1.0, 2.0), (2, 1.0, 2.0), (3, 1.0, 2.0)]))

    def test_only_the_callback_that_lost_coverage_counts(self):
        self.assertEqual(self.ratchet(1, {1: 1, 2: 1, 3: 0}), (1, [(3, 1.0, 2.0)]))

    def test_the_same_or_better_coverage_passes(self):
        self.assertEqual(self.ratchet(0, 0), (0, []))
        self.assertEqual(self.ratchet(0, 1), (0, []))

    def test_callbacks_below_an_edit_are_followed_to_their_new_line(self):
        code = "call(() => 1);\ncall(() => 2);\ncall(() => 1);\n"
        moved = "const start = 0;\n" + code
        self.assertEqual(self.ratchet(1, {2: 1, 3: 0, 4: 1}, moved), (1, [(3, 1.0, 2.0)]))
        self.assertEqual(self.ratchet({1: 1, 2: 0, 3: 1}, {2: 1, 3: 0, 4: 1}, "const start = 0;\n" + moved.split("\n", 1)[1]), (0, []))

    def test_two_callbacks_on_one_line_are_kept_apart(self):
        code = "call(() => 1, (x) => { return x ? 1 : 2; });\n"
        self.assertEqual(self.ratchet({1: 1}, {1: 0}, code=code), (1, [(1, 1.0, 2.0), (1, 2.0, 6.0)]))


if __name__ == "__main__":
    unittest.main()

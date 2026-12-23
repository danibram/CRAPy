# Purpose: Check that get, set and static separate methods without making an edited method look new.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr085_kinds.py -v
"""Compare edits that keep, change or add the kind of a method."""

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


BODY = "{ if (this.b) return %d; else return %d; }"


FORMS = ("slot() BODY", "static slot() BODY", "get slot() BODY", "static get slot() BODY", "async slot() BODY")


class Kinds(Repository):
    def check(self, cases, expected):
        """Compare every case in one run. Each case is a file with a base and a candidate."""
        for side, number in ((0, 1), (1, 2)):
            for index, case in enumerate(cases):
                self.write(f"case{index}.ts", case[side].replace("BODY", BODY % (number, number)) + "\n")
            if number == 1:
                self.commit()
        _, change = self.report(".", "--diff", "--ratchet")
        for index, case in enumerate(cases):
            path = f"case{index}.ts"
            result = "same"
            if any(item["path"] == path and item["worsened"] for item in change["comparison"]["changes"]):
                result = "worse"
            if any(error.startswith(path) for error in change["errors"]):
                result = "unverified"
            with self.subTest(before=case[0], after=case[1]):
                self.assertEqual(result, expected)

    def test_a_change_of_kind_keeps_the_existing_debt(self):
        self.check([("class A { %s }" % old, "class A { %s }" % new) for old in FORMS for new in FORMS], "same")

    def test_methods_that_share_a_name_are_told_apart(self):
        forms = ("class A { get slot() BODY set slot(v) BODY }", "class A { static slot() BODY slot() BODY }", "const api = { get slot() BODY, set slot(v) BODY };")
        self.check([(form, form) for form in forms], "same")

    def test_a_function_inside_a_method_follows_its_method(self):
        inner = "class A { %s slot() { function run() BODY return run(); } }"
        self.check([(inner % old, inner % new) for old, new in (("", "static"), ("static", ""), ("get", ""))], "same")
        pair = "class A { get slot() { function run() BODY return run(); } set slot(v) { function run() BODY run(); } }"
        self.check([(pair, pair)], "same")

    def test_a_second_method_with_the_same_name_is_new_debt(self):
        one = "class A { get slot() BODY %s }"
        self.check([(one % "", one % extra) for extra in ("static slot() BODY", "set slot(v) BODY")], "worse")

    def test_removing_one_of_two_methods_is_not_debt(self):
        self.check([("class A { static slot() BODY slot() BODY }", "class A { slot() BODY }")], "same")

    def test_two_changes_of_kind_that_cannot_be_told_apart_are_unverified(self):
        self.check([("class A { static slot() BODY slot() BODY }", "class A { get slot() BODY set slot(v) BODY }")], "unverified")

    def test_the_report_shows_the_key_as_the_name(self):
        self.write("a.ts", "class A { get slot() { return 1; } static make() { return 1; } static async 'load'() { return 1; } set ['size'](v) { v; } #own() { return 1; } }\n")
        _, report = self.report("a.ts")
        self.assertEqual([f["name"] for f in report["files"][0]["functions"]], ["slot", "make", "load", "size", "#own"])


if __name__ == "__main__":
    unittest.main()

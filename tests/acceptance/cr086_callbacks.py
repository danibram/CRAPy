# Purpose: Check that functions inside a method follow it when its kind changes, at a linear cost.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr086_callbacks.py -v
"""Compare edits that only change the kind of a method that holds callbacks."""

import json
import os
import resource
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


KINDS = ("%s() {", "static %s() {", "get %s() {", "set %s(v) {", "static get %s() {", "async %s() {")
CALLBACKS = {
    "one": ("x => x",),
    "distinct": ("x => x", "y => y + 1"),
    "identical": ("x => x", "x => x"),
    "three": ("x => x", "function () { if (q) { return 1; } else { return 1; } }", "x => x"),
    "nested": ("x => { use(y => y); return use(z => z + 1); }", "function run() { return use(x => x); }"),
}


def method(kind, callbacks, number=0):
    lines = [kind % "slot", *(f"  use({text});" for text in callbacks), f"  if (this.b) {{ return {number}; }}", "}"]
    return "\n".join(lines) + "\n"


class Callbacks(Repository):
    def check(self, cases, expected):
        """Compare every case in one run. Each case is a file with a base and a candidate."""
        for side in (0, 1):
            for index, case in enumerate(cases):
                self.write(f"case{index}.ts", case[side])
            if side == 0:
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

    def test_callbacks_follow_a_change_of_kind(self):
        cases = []
        for callbacks in CALLBACKS.values():
            for old in KINDS:
                for new in KINDS:
                    cases.append(tuple("class A {\n" + method(kind, callbacks) + "}\n" for kind in (old, new)))
        self.check(cases, "same")

    def test_callbacks_follow_a_change_of_kind_with_an_edit_in_the_method(self):
        cases = []
        for callbacks in CALLBACKS.values():
            for old, new in ((KINDS[0], KINDS[1]), (KINDS[1], KINDS[0]), (KINDS[0], KINDS[3]), (KINDS[2], KINDS[0])):
                cases.append(("class A {\n" + method(old, callbacks) + "}\n", "class A {\n" + method(new, callbacks, 1) + "}\n"))
        self.check(cases, "same")

    def test_a_worse_callback_is_new_debt_after_a_change_of_kind(self):
        worse = "function run() { if (q) { return 1; } else { return 1; } }"
        cases = []
        for old, new in ((KINDS[0], KINDS[1]), (KINDS[2], KINDS[0])):
            cases.append(("class A {\n" + method(old, ("function run() { return 1; }",)) + "}\n", "class A {\n" + method(new, (worse,)) + "}\n"))
        self.check(cases, "worse")

    def test_callbacks_stay_with_their_own_accessor(self):
        pair = "class A {\n" + method(KINDS[2], ("x => x", "y => y")) + method(KINDS[3], ("x => x", "y => y")) + "}\n"
        self.check([(pair, pair + "// note\n"), (pair, "// note\n" + pair)], "same")

    def cpu(self, line, count):
        self.write("a.js", "class A {\n" + "".join(line.format(index) for index in range(count)) + "}\n")
        self.commit()
        with (self.root / "a.js").open("a") as file:
            file.write("// note\n")
        times = []
        for _ in range(2):
            before = resource.getrusage(resource.RUSAGE_CHILDREN)
            self.assertEqual(self.crapy(".", "--diff", "--ratchet").returncode, 0)
            after = resource.getrusage(resource.RUSAGE_CHILDREN)
            times.append(after.ru_utime - before.ru_utime)
        return min(times)

    def test_a_callback_in_each_method_costs_about_as_much_as_a_method(self):
        plain = self.cpu(" m{0}() {{ fn(0); }} n{0}() {{ fn(0); }}\n", 4000)
        callbacks = self.cpu(" m{0}() {{ fn(() => 0); }}\n", 4000)
        self.assertLess(callbacks, plain * 2.5)


if __name__ == "__main__":
    unittest.main()

# Purpose: Check that only functions the change touches can explain an added, edited or removed function.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr089_pool.py -v
"""Compare small changes in a repository full of untouched functions that look alike."""

import json
import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"
GIT = ["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "core.hooksPath=/dev/null"]

# The change leaves these files alone. They have two identical callbacks, a named function and
# a callback inside another, which has no named owner.
QUIET = """export const list = [1, 2].map((x) => x + 1);
on("a", () => 1);
on("b", () => 1);
on("c", (x) => { return x ? 1 : 2; });
on("d", () => { list.forEach((y) => { list.map((z) => z + y); }); });
export function run(x) { return x; }
"""
EDITED = 'start();\non("load", (x) => x * 2);\nstop();\n'
DEEP = "(x) => { if (x) { if (x > 1) { if (x > 2) { if (x > 3) { if (x > 4) { return 1; } } } } } return 0; }"


class Pool(unittest.TestCase):
    def compare(self, before, after):
        """Return the exit code, the verdict, the errors and the new violations as (path, line)."""
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder).resolve()

            def write(files):
                for name, text in files.items():
                    path = root / name
                    path.parent.mkdir(parents=True, exist_ok=True)
                    path.write_text(text) if text is not None else path.unlink()

            subprocess.run([*GIT, "init", "-q"], cwd=root, check=True)
            write({f"quiet/{name}": QUIET for name in ("one.ts", "two.ts", "three.ts")} | before)
            subprocess.run([*GIT, "add", "."], cwd=root, check=True)
            subprocess.run([*GIT, "commit", "-qm", "base"], cwd=root, check=True)
            write(after)
            run = subprocess.run([CRAPY, ".", "--diff", "--ratchet", "--json"], cwd=root, capture_output=True, text=True)
        report = json.loads(run.stdout)
        worse = {(row["path"], row["line"]) for row in report["comparison"]["changes"] if row["worsened"]}
        self.unmatched = report["comparison"]["unmatched"]
        return run.returncode, report["verdict"], report["errors"], sorted(worse)

    def test_a_removed_callback_is_removed(self):
        self.assertEqual(self.compare({"a.ts": EDITED}, {"a.ts": "start();\nstop();\n"}), (0, "continue", [], []))

    def test_an_added_callback_is_new(self):
        self.assertEqual(self.compare({"a.ts": "start();\nstop();\n"}, {"a.ts": EDITED}), (0, "continue", [], []))
        self.assertEqual(self.compare({}, {"quiet/one.ts": 'on("z", (x) => x * 3);\n' + QUIET}), (0, "continue", [], []))

    def test_an_added_callback_over_a_limit_fails(self):
        for before, after, line in (
            ({"a.ts": "start();\n"}, {"a.ts": f"start();\non('x', {DEEP});\n"}, ("a.ts", 2)),
            ({}, {"quiet/two.ts": f"on('x', {DEEP});\n{QUIET}"}, ("quiet/two.ts", 1)),
        ):
            with self.subTest(after=after):
                self.assertEqual(self.compare(before, after), (1, "review", [], [line]))

    def test_an_added_function_can_share_its_name_with_an_untouched_one(self):
        self.assertEqual(self.compare({"a.ts": "start();\n"}, {"a.ts": "start();\nfunction run(x) { return x + 5; }\n"}), (0, "continue", [], []))
        deep = DEEP.replace("(x) =>", "function run(x)")
        self.assertEqual(self.compare({"a.ts": "start();\n"}, {"a.ts": f"start();\n{deep}\n"}), (1, "review", [], [("a.ts", 2)]))

    def test_one_of_two_identical_callbacks_can_go(self):
        after = QUIET.replace('on("b", () => 1);\n', "")
        self.assertEqual(self.compare({}, {"quiet/one.ts": after}), (0, "continue", [], []))

    def test_untouched_debt_stays_old_when_lines_move(self):
        old = f"start();\non('x', {DEEP});\n"
        self.assertEqual(self.compare({"a.ts": old}, {"a.ts": 'on("new", () => 9);\n' + old}), (0, "continue", [], []))

    def places(self, before, after):
        """Check that the change is new debt and return the possible matches of each function."""
        self.assertEqual(self.compare(before, after)[:3], (1, "review", []))
        found = {}
        for error in self.unmatched:
            match = re.match(r"(\S+:\d+) The .* in the (base|candidate) has (\d+) possible match(?:es)? in the \w+(?: at|, including) (.*)\.$", error)
            self.assertTrue(match, error)
            places = match[4].split(", ")
            self.assertEqual(int(match[3]), len(places), error)
            found[match[2], match[1]] = places
        return found

    def test_an_edited_callback_over_a_limit_lists_only_its_own_line(self):
        after = EDITED.replace("(x) => x * 2", DEEP)
        self.assertEqual(self.places({"a.ts": EDITED}, {"a.ts": after}).get(("candidate", "a.ts:2")), ["a.ts:2"])

    def test_a_callback_that_moves_and_grows_lists_its_old_place(self):
        after = {"a.ts": "start();\nstop();\n", "b.ts": f"begin();\non('load', {DEEP});\n"}
        self.assertEqual(self.places({"a.ts": EDITED, "b.ts": "begin();\n"}, after).get(("candidate", "b.ts:2")), ["a.ts:2"])

    def test_two_edited_callbacks_list_each_other(self):
        before = 'on("a", (x) => x * 2);\non("b", (x) => x * 3);\n'
        after = f"on('a', {DEEP});\non('b', {DEEP.replace('return 1', 'return 7')});\n"
        found = self.places({"a.ts": before}, {"a.ts": after})
        self.assertEqual([found.get(("candidate", f"a.ts:{n}")) for n in (1, 2)], [["a.ts:1", "a.ts:2"]] * 2)


if __name__ == "__main__":
    unittest.main()

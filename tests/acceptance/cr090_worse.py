# Purpose: Check that a function worse than every possible match counts as new debt, and only then.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr090_worse.py -v
"""Make functions that CRAPy cannot pair worse and read the rows it reports."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"
GIT = ["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "core.hooksPath=/dev/null"]


def deep(result, head="(x) =>"):
    """A function with cognitive 15 and nesting 5. The default nesting limit is 4."""
    return f"{head} {{ if (x) {{ if (x > 1) {{ if (x > 2) {{ if (x > 3) {{ if (x > 4) {{ return {result}; }} }} }} }} }} return 0; }}"


class Worse(unittest.TestCase):
    def run_diff(self, before, after, *args, policy="", coverage=None):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder).resolve() / "work"
            root.mkdir()
            for name, text in before.items():
                (root / name).write_text(text)
            subprocess.run([*GIT, "init", "-q"], cwd=root, check=True)
            subprocess.run([*GIT, "add", "."], cwd=root, check=True)
            subprocess.run([*GIT, "commit", "-qm", "base"], cwd=root, check=True)
            for name, text in after.items():
                (root / name).write_text(text)
            (root.parent / "policy.toml").write_text(policy)
            args = [*args, "--config", root.parent / "policy.toml"]
            for flag, lines in (coverage or {}).items():
                report = root.parent / f"{flag}.info"
                report.write_text("SF:a.js\n" + "".join(f"DA:{n},1\n" for n in lines) + "end_of_record\n")
                args += [f"--{flag}", report]
            return subprocess.run([CRAPY, ".", "--diff", *args], cwd=root, capture_output=True, text=True)

    def compare(self, before, after, **options):
        """Return the exit code, the verdict and the rows that got worse as (path, line, metric, after)."""
        run = self.run_diff(before, after, "--ratchet", "--json", **options)
        report = json.loads(run.stdout)
        comparison = report["comparison"]
        self.assertEqual((report["verdict"], report["errors"]), (comparison["verdict"], comparison["errors"]))
        rows = [row for row in comparison["changes"] if row["status"] == "unmatched"]
        for row in rows:
            self.assertEqual((row["before"], row["worsened"]), (None, True), row)
            place = f"{row['path']}:{row['line']} "
            self.assertTrue(any(line.startswith(place) and "in the candidate has" in line for line in comparison["unmatched"]), row)
        self.assertEqual([row for row in comparison["changes"] if row["worsened"]], rows)
        return run.returncode, report["verdict"], [(row["path"], row["line"], row["metric"], row["after"]) for row in rows]

    # Low limits keep the sources short. flat(n) has cognitive 2n and nesting 1.
    # tall(3) has cognitive 9 and nesting 3. tall(4) has 14 and 4.
    LOW = "cognitive = 1\nnesting = 1\ncode_lines = 50\n"

    @staticmethod
    def flat(count, result=0):
        return "call((x) => { " + "if (x) { a(); } " * count + f"return {result}; }});\n"

    @staticmethod
    def tall(depth, result=0):
        return "call((x) => { " + "if (x) { " * depth + "a(); " + "} " * depth + f"return {result}; }});\n"

    def test_a_callback_that_crosses_a_limit_is_new_debt(self):
        run = self.compare({"a.js": "call((x) => 1);\n"}, {"a.js": f"call({deep(1)});\n"})
        self.assertEqual(run, (1, "review", [("a.js", 1, "nesting", 5)]))

    def test_old_debt_that_grows_is_new_debt(self):
        for before, after, rows in (
            ((3,), (4,), [("a.js", 1, "cognitive", 8)]),
            ((3, 5), (6, 0), [("a.js", 1, "cognitive", 12)]),
            ((3, 5), (6, 7), [("a.js", 1, "cognitive", 12), ("a.js", 2, "cognitive", 14)]),
        ):
            with self.subTest(before=before, after=after):
                files = ({"a.js": "".join(self.flat(n, side) for n in counts)} for side, counts in ((1, before), (2, after)))
                self.assertEqual(self.compare(*files, policy=self.LOW), (1, "review", rows))

    def test_debt_that_one_possible_match_explains_stays_unverified(self):
        for before, after in (((3,), (3,)), ((4,), (3,)), ((3, 5), (5, 0)), ((3, 5), (4, 0)), ((3, 5), (6, 5))):
            with self.subTest(before=before, after=after):
                files = ({"a.js": "".join(self.flat(n, side) for n in counts)} for side, counts in ((1, before), (2, after)))
                self.assertEqual(self.compare(*files, policy=self.LOW)[:2], (2, "unverified"))

    def test_only_limits_that_get_worse_against_every_match_count(self):
        both, nesting = [("a.js", 1, "cognitive", 14), ("a.js", 1, "nesting", 4)], [("a.js", 1, "nesting", 4)]
        # The last one has cognitive 15 and nesting 2, so each match beats it on one limit.
        mixed = "call((x) => { " + "if (x) { if (x) { a(); } } " * 3 + "return 0; });\n"
        for flat, after, expected in ((5, self.tall(4), (1, "review", both)), (9, self.tall(4), (1, "review", nesting)), (20, mixed, (2, "unverified", []))):
            with self.subTest(flat=flat):
                self.assertEqual(self.compare({"a.js": self.flat(flat) + self.tall(3)}, {"a.js": after}, policy=self.LOW), expected)

    def test_a_function_that_moves_and_grows_is_new_debt(self):
        for count, expected in ((4, (1, "review", [("b.js", 2, "cognitive", 8)])), (3, (2, "unverified", [])), (2, (2, "unverified", []))):
            with self.subTest(count=count):
                run = self.compare({"a.js": "start();\n" + self.flat(3), "b.js": "begin();\n"}, {"a.js": "start();\n", "b.js": "begin();\n" + self.flat(count, 5)}, policy=self.LOW)
                self.assertEqual(run, expected)

    def test_a_sample_of_the_matches_is_not_enough(self):
        for count, expected in ((20, (1, "review")), (21, (2, "unverified"))):
            with self.subTest(count=count):
                before = "".join(self.flat(0, n) for n in range(count))
                after = self.flat(3) + "".join(self.flat(0, n + 50) for n in range(1, count))
                self.assertEqual(self.compare({"a.js": before}, {"a.js": after}, policy=self.LOW)[:2], expected)

    def test_an_open_doubt_beats_a_certain_worsening(self):
        before = {"a.js": self.flat(3), "b.js": "class B { m() { return 1; } }\n"}
        after = {"a.js": self.flat(3, 1), "b.js": "class B { m() { return 1; } }\nfunction f(x) { if (x) { a(); } if (x) { a(); } }\n"}
        run = self.run_diff(before, after, "--ratchet", "--json", policy=self.LOW)
        report = json.loads(run.stdout)
        self.assertEqual((run.returncode, report["verdict"]), (2, "unverified"))
        self.assertIn("f", [row["function"] for row in report["comparison"]["changes"] if row["worsened"]])

    def test_a_missing_measurement_of_a_match_stays_unverified(self):
        files = ({"a.js": self.flat(count)} for count in (3, 4))
        before, after = files
        for reports, code in (({"coverage": [1]}, 2), ({"base-coverage": [1]}, 2), ({"coverage": [1], "base-coverage": [1]}, 1)):
            with self.subTest(reports=sorted(reports)):
                run = self.compare(before, after, policy=self.LOW + "max_crap = 900\n", coverage=reports)
                self.assertEqual(run[0], code)

    def test_the_text_names_the_function_and_its_limit(self):
        run = self.run_diff({"a.js": self.flat(3)}, {"a.js": self.flat(4)}, "--ratchet", policy=self.LOW)
        self.assertEqual(run.returncode, 1)
        self.assertRegex(run.stdout, r"(?m)^  a\.js:1 <anonymous>  cognitive .* -> 8(\.00)? \(limit 1(\.00)?\)$")
        self.assertRegex(run.stdout, r"(?m)^Unmatched  2 functions ")
        self.assertNotIn("Unverified", run.stdout)


if __name__ == "__main__":
    unittest.main()

# Purpose: Check calls, identical branches and duplicate bodies for nested generic tags.
# Invariants: Standard library and the built CLI only. Formatting the type cannot change the call or its fingerprint.
# Verify: python3 -I tests/acceptance/cr083_tags.py -v
"""Compare tags with adjacent and separated closing brackets."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"


def scan(code, name="a.ts", context=False):
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        (root / name).write_text(code)
        args = [CRAPY, name, "--json"]
        if context:
            (root / "c.toml").write_text("clone_min_tokens = 1\n")
            args.extend(["--context", "--config", "c.toml"])
        run = subprocess.run(args, cwd=root, capture_output=True, text=True)
    return run.returncode, json.loads(run.stdout)


TAGS = (
    ("a.ts", "sql<Array<X[]>>`x`", " "),
    ("a.tsx", "db.query<ReadonlyArray<Row[]>>`select ${id}`", "\n    "),
    ("a.cts", "db.sql<Map<string, Row[]>>`rows`", "\t"),
)


def branches(first, second):
    return f"function f(b) {{ if (b) {{ return {first}; }} else {{ return {second}; }} }}\n"


def bodies(first, second):
    return f"function f() {{ return {first}; }}\nfunction g() {{ return {second}; }}\n"


class Tags(unittest.TestCase):
    def test_separated_brackets_keep_both_calls_and_trigger_review(self):
        for name, tag, gap in TAGS:
            with self.subTest(name=name, tag=tag, gap=gap):
                spaced = tag.replace(">>", ">" + gap + ">")
                status, report = scan(branches(tag, spaced), name)
                self.assertEqual(report["errors"], [])
                function = report["files"][0]["functions"][0]
                self.assertEqual((function["calls"], function["identical_branches"]), (2, 1))
                self.assertEqual((status, report["verdict"]), (1, "review"))
                self.assertEqual([finding["metric"] for finding in report["findings"]], ["identical_branches"])

    def test_separated_brackets_keep_duplicate_bodies(self):
        for name, tag, gap in TAGS:
            with self.subTest(name=name, tag=tag, gap=gap):
                spaced = tag.replace(">>", ">" + gap + ">")
                status, report = scan(bodies(tag, spaced), name, context=True)
                self.assertEqual((status, report["verdict"], report["errors"]), (0, "continue", []))
                self.assertEqual(report["summary"]["duplicate_functions"], 2)
                self.assertEqual([f["calls"] for f in report["files"][0]["functions"]], [1, 1])

    def test_compact_tags_count_as_calls_and_duplicates(self):
        tag = "sql<Array<X[]>>`x`"
        status, report = scan(branches(tag, tag))
        self.assertEqual((status, report["verdict"], report["errors"]), (1, "review", []))
        function = report["files"][0]["functions"][0]
        self.assertEqual((function["calls"], function["identical_branches"]), (2, 1))
        status, report = scan(bodies(tag, tag), context=True)
        self.assertEqual((status, report["verdict"], report["summary"]["duplicate_functions"]), (0, "continue", 2))

    def test_different_types_and_literals_keep_bodies_distinct(self):
        for other in ("sql<Array<Y[]>>`x`", "sql<Array<X[]>>`y`"):
            with self.subTest(other=other):
                status, report = scan(bodies("sql<Array<X[]>>`x`", other), context=True)
                self.assertEqual((status, report["verdict"], report["errors"]), (0, "continue", []))
                self.assertEqual(report["summary"]["duplicate_functions"], 0)
                self.assertEqual([f["calls"] for f in report["files"][0]["functions"]], [1, 1])

    def test_a_comparison_with_a_template_is_not_a_call(self):
        status, report = scan("function f(a, b) { return a < b[0] > `x`; }\n")
        self.assertEqual((status, report["verdict"], report["errors"]), (0, "continue", []))
        self.assertEqual(report["files"][0]["functions"][0]["calls"], 0)

    def test_malformed_nested_types_stay_unverified(self):
        for tag in ("sql<Array<X[> >`x`", "sql<Array<X[]]> >`x`"):
            with self.subTest(tag=tag):
                status, report = scan(f"function f() {{ return {tag}; }}\n")
                self.assertEqual((status, report["verdict"]), (2, "unverified"))
                self.assertTrue(any("parser rejected" in error for error in report["errors"]), report["errors"])


if __name__ == "__main__":
    unittest.main()

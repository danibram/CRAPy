# Purpose: Check that a function without a certain match only blocks the comparison when the verdict depends on it.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr090_unmatched.py -v
"""Edit callbacks that CRAPy cannot pair and read the verdict, the errors and the unmatched list."""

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


class Unmatched(unittest.TestCase):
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
        """Return the exit code, both verdicts, the errors and the unmatched list."""
        run = self.run_diff(before, after, "--ratchet", "--json", **options)
        report = json.loads(run.stdout)
        self.assertEqual(report["errors"], report["comparison"]["errors"])
        return run.returncode, report["verdict"], report["comparison"]["verdict"], report["errors"], report["comparison"].get("unmatched")

    TIED = ({"a.js": "call((x) => 1);\ncall((x) => 2);\n"}, {"a.js": "call((x) => 3);\ncall((x) => 4);\n"})

    def test_edited_callbacks_within_the_limits_do_not_block(self):
        sentence = "a.js:%d The unnamed function in the %s has 2 possible matches in the %s at a.js:1, a.js:2."
        unmatched = [sentence % (line, *sides) for sides in (("base", "candidate"), ("candidate", "base")) for line in (1, 2)]
        self.assertEqual(self.compare(*self.TIED), (0, "continue", "continue", [], unmatched))

    def test_a_comparison_without_doubts_has_an_empty_list(self):
        before, after = ({"a.js": f"function f() {{ return {n}; }}\n"} for n in (1, 2))
        self.assertEqual(self.compare(before, after), (0, "continue", "continue", [], []))

    LINE = "Unmatched  %s no certain match in the other revision. This does not affect the verdict. See --json for the list."

    def test_the_text_counts_them_in_one_line(self):
        for args in ((), ("--ratchet",)):
            run = self.run_diff(*self.TIED, *args)
            lines = [line for line in run.stdout.splitlines() if line.startswith("Un")]
            self.assertEqual((run.returncode, len(lines)), (0, 1), run.stdout)
            self.assertEqual(lines[0], self.LINE % "4 functions have")
        run = self.run_diff({"a.js": f"call({deep(1)});\n"}, {"a.js": f"call({deep(2)});\n"}, "--ratchet")
        self.assertEqual(run.returncode, 2)
        self.assertIn(self.LINE % "1 function has", run.stdout.splitlines())
        run = self.run_diff({"a.js": "function f() { return 1; }\n"}, {"a.js": "function f() { return 2; }\n"})
        self.assertNotIn("Unmatched", run.stdout)

    def test_a_removed_or_replaced_callback_over_a_limit_does_not_block(self):
        before = {"a.js": f"call({deep(1)});\ncall((x) => 2);\n"}
        for after in ("call((x) => 3);\ncall((x) => 4);\n", "call((x) => 3);\n"):
            with self.subTest(after=after):
                self.assertEqual(self.compare(before, {"a.js": after})[:4], (0, "continue", "continue", []))

    def test_a_confirmed_regression_is_still_reported_next_to_a_doubt(self):
        before, after = (files["a.js"] for files in self.TIED)
        run = self.compare({"a.js": before + "function f(x) { return x; }\n"}, {"a.js": after + deep(1, "function f(x)") + "\n"})
        self.assertEqual((*run[:4], len(run[4])), (1, "review", "review", [], 4))

    def test_debt_that_can_be_old_still_blocks(self):
        for before, after in (
            (f"call({deep(1)});\n", f"call({deep(2)});\n"),
            (f"call({deep(1)});\ncall((x) => 2);\n", f"call({deep(3)});\ncall({deep(4)});\n"),
        ):
            with self.subTest(before=before):
                code, verdict, comparison, errors, unmatched = self.compare({"a.js": before}, {"a.js": after})
                self.assertEqual((code, verdict, comparison), (2, "unverified", "unverified"))
                self.assertEqual(["in the candidate has" in error for error in errors], [True] * after.count("call"))
                self.assertEqual(["in the base has" in line for line in unmatched or []], [True] * before.count("call"))

    def test_a_missing_measurement_still_blocks(self):
        before, after = {"a.js": "call((x) => 1);\n"}, {"a.js": "call((x) => 2);\n"}
        options = {"policy": "max_crap = 30\n"}
        self.assertEqual(self.compare(before, after, coverage={"base-coverage": [1]}, **options)[:2], (2, "unverified"))
        both = {"coverage": [1], "base-coverage": [1]}
        self.assertEqual(self.compare(before, after, coverage=both, **options)[:4], (0, "continue", "continue", []))

    def test_the_guide_for_agents_explains_both_lists(self):
        guide = (ROOT / "docs/agents.md").read_text().split("### `compare_changes`")[1]
        self.assertNotIn("An unresolved match appears in `errors`.", guide)
        for name in ("`comparison.unmatched`", '`"unmatched"`', "`errors`"):
            self.assertIn(name, guide)


if __name__ == "__main__":
    unittest.main()

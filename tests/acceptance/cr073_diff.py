# Purpose: Check that --diff honors the options, the exit codes and the coverage it is given.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr073_diff.py -v
"""Run --diff and --ratchet with coverage, context, details, errors and a closed pipe."""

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


F = "function f(x) { return x ? 1 : 0; }\n"


class Diff(Repository):
    def coverage(self, before, after, *extra, policy="max_crap = 2\n"):
        self.write("f.js", F)
        self.write("policy.toml", policy)
        self.commit()
        for name, hits in (("base.info", before), ("now.info", after)):
            self.write(name, f"SF:f.js\nDA:1,{hits}\nend_of_record\n")
        return self.report(".", "--diff", "--ratchet", "--config", "policy.toml", "--coverage", "now.info", "--base-coverage", "base.info", *extra)

    def test_losing_coverage_is_a_new_violation_without_an_edit(self):
        code, change = self.coverage(1, 0)
        rows = [(row["function"], row["metric"], row["before"], row["after"], row["worsened"]) for row in change["comparison"]["changes"]]
        self.assertEqual((code, rows), (1, [("f", "crap", 2.0, 6.0, True)]))

    def test_the_same_or_better_coverage_passes(self):
        self.assertEqual(self.coverage(0, 0)[0], 0)
        self.assertEqual(self.report(".", "--diff", "--ratchet", "--config", "policy.toml", "--coverage", "now.info", "--base-coverage", "base.info")[1]["comparison"]["changes"], [])
        self.write("now.info", "SF:f.js\nDA:1,1\nend_of_record\n")
        self.assertEqual(self.report(".", "--diff", "--ratchet", "--config", "policy.toml", "--coverage", "now.info", "--base-coverage", "base.info")[0], 0)

    def test_an_early_error_names_the_mode_that_was_asked_for(self):
        self.write("f.js", F)
        self.commit()
        for flags, mode in ((["--diff=nothing"], "diff"), (["--diff=nothing", "--ratchet"], "ratchet")):
            code, change = self.report(".", *flags)
            self.assertEqual((code, change["mode"], change["verdict"]), (2, mode, "unverified"))

    def test_context_reaches_the_candidate(self):
        self.write("tax.ts", "export function tax(c: number): number {\n  return c;\n}\n")
        self.write("total.ts", 'import { tax } from "./tax";\nexport function total(c: number): number {\n  return tax(c);\n}\n')
        self.commit()
        plain = self.report(".", "--context")[1]
        candidate = self.report(".", "--diff", "--context")[1]["candidate"]
        self.assertEqual(plain["modules"]["javascript_and_typescript"]["tax.ts"]["fan_in"], 1)
        self.assertEqual(candidate["modules"], plain["modules"])
        self.assertEqual(candidate["summary"]["duplicate_functions"], plain["summary"]["duplicate_functions"])
        self.assertNotIn("modules", self.report(".", "--diff")[1]["candidate"])

    def test_function_details_reach_the_text(self):
        self.write("f.js", F)
        self.commit()
        plain = self.crapy(".", "--functions", "--explain").stdout.splitlines()
        self.assertIn("f.js:1", "\n".join(plain))
        change = self.crapy(".", "--diff", "--functions", "--explain").stdout
        for line in plain[next(i for i, line in enumerate(plain) if "f.js:1" in line):]:
            self.assertIn(line, change)
        self.assertNotIn("f.js:1", self.crapy(".", "--diff").stdout)

    def test_a_closed_pipe_keeps_the_exit_code(self):
        self.write("bad.js", "function g(x) { if (x) { return 1; } else { return 1; } }\n" * 3000)
        self.commit()
        for args in ([".", "--json"], [".", "--functions"], [".", "--diff"], [".", "--diff", "--json"]):
            process = subprocess.Popen([CRAPY, *args], cwd=self.root, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            process.stdout.close()
            errors = process.stderr.read()
            process.stderr.close()
            self.assertEqual((process.wait(), errors), (1, ""), args)


if __name__ == "__main__":
    unittest.main()

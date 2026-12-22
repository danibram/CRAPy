# Purpose: Check that every measure sees the code a retry blanked, once and whatever its spacing.
# Invariants: Standard library and the built CLI only. Each case has a control that must not change.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr076_tokens.py -v
"""Compare tokens, copies, branches and comments in code the grammar reads on a second try."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"
FIELDS = "".join(f"{name}: string; " for name in "abcdefghijk")


def scan(name, code, *args):
    with tempfile.TemporaryDirectory() as folder:
        (Path(folder) / name).write_text(code)
        run = subprocess.run([CRAPY, name, "--json", *args], cwd=folder, capture_output=True, text=True)
    report = json.loads(run.stdout)
    assert not report["errors"], report["errors"]
    return run.returncode, report


def functions(report):
    return report["files"][0]["functions"]


class Tokens(unittest.TestCase):
    def test_blanked_code_counts_as_tokens(self):
        source = "function f() {{ return sql<{{ {} }}[]>`x`; }}\nfunction g() {{ return sql<{{ {} }}[]>`x`; }}\n"
        _, report = scan("a.ts", source.format(FIELDS, FIELDS), "--context")
        # Eleven fields of four tokens, plus the braces, brackets and the call itself.
        self.assertTrue(all(f["tokens"] >= 50 for f in functions(report)), [f["tokens"] for f in functions(report)])
        self.assertEqual(report["summary"]["duplicate_functions"], 2)
        _, report = scan("a.ts", source.format(FIELDS, FIELDS.replace("k:", "z:")), "--context")
        self.assertEqual(report["summary"]["duplicate_functions"], 0)

    def test_tokens_match_the_same_code_without_a_retry(self):
        plain = scan("a.rs", "fn f() { n::<1, 2>(); }\n")[1]
        minus = scan("a.rs", "fn f() { n::<-1, 2>(); }\n")[1]
        self.assertEqual(functions(minus)[0]["tokens"], functions(plain)[0]["tokens"] + 1)
        self.assertEqual(functions(scan("a.rs", "fn f() { n::<1, 2>(); // note\n}\n")[1])[0]["tokens"], functions(plain)[0]["tokens"])

    def test_spacing_inside_an_import_type_is_not_a_difference(self):
        source = "function f(b: boolean) {{ if (b) {{ return original<typeof import('x')>(); }} else {{ return original<typeof {}>(); }} }}\n"
        for other, found in (("import( 'x' )", 1), ("import(/* note */ 'x')", 1), ("import('x')", 1), ("import('y')", 0)):
            code, report = scan("a.ts", source.format(other))
            self.assertEqual((code, functions(report)[0]["identical_branches"]), (found, found), other)

    def test_statements_with_different_signs_do_not_repeat(self):
        for second, repeated in (("1", 0), ("-1", 1)):
            _, report = scan("a.rs", f"fn f() {{ n::<-1>(); n::<{second}>(); }}\n", "--health-model", "v3")
            self.assertEqual(functions(report)[0]["experimental"]["local_duplicate_statements"], repeated, second)

    def test_each_comment_counts_once(self):
        source = "//! TODO one\n/// TODO two\nfn f() {}\n// TODO three\n/* TODO four */\n/** TODO five */\nfn g() {}\n"
        self.assertEqual(scan("a.rs", source)[1]["summary"]["todo_comments"], 5)
        self.assertEqual(scan("a.ts", "/** TODO one */\nfunction f() {} // TODO two\n")[1]["summary"]["todo_comments"], 2)


if __name__ == "__main__":
    unittest.main()

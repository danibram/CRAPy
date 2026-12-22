# Purpose: Check that a retried file keeps the meaning, the lines and the comments of its original code.
# Invariants: Standard library and the built CLI only. Each case has a control that must not change.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr072_meaning.py -v
"""Compare what CRAPy reports for syntax its grammar cannot read with what the author wrote."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"


def scan(name, code):
    with tempfile.TemporaryDirectory() as folder:
        (Path(folder) / name).write_text(code)
        run = subprocess.run([CRAPY, name, "--json"], cwd=folder, capture_output=True, text=True)
    return run.returncode, json.loads(run.stdout)


def branches(name, code, function="f"):
    code, report = scan(name, code)
    assert not report["errors"], report["errors"]
    found = next(f for f in report["files"][0]["functions"] if f["name"] == function)
    return code, found["identical_branches"], found["code_lines"]


class Meaning(unittest.TestCase):
    def test_a_minus_sign_makes_two_branches_different(self):
        source = "fn n<const N: i8>() -> i8 {{ N }}\nfn f(b: bool) -> i8 {{ if b {{ n::<{}>() }} else {{ n::<{}>() }} }}\n"
        self.assertEqual(branches("a.rs", source.format("-1", "1"))[:2], (0, 0))
        self.assertEqual(branches("a.rs", source.format("1", "-1"))[:2], (0, 0))
        self.assertEqual(branches("a.rs", source.format("-1", "-1"))[:2], (1, 1))

    def test_type_arguments_make_two_templates_different(self):
        source = ("function f(b: boolean) {{\n  if (b) {{\n    return sql<{{\n      {}: string\n    }}[]>`select *`;\n"
                  "  }} else {{\n    return sql<{{\n      {}: string\n    }}[]>`select *`;\n  }}\n}}\n")
        self.assertEqual(branches("a.ts", source.format("id", "name")), (0, 0, 11))
        self.assertEqual(branches("a.ts", source.format("id", "id")), (1, 1, 11))

    def test_comments_in_export_attributes_still_count(self):
        for clause in ("with /* TODO */ { type: 'text' }", "with { type: 'text' /* TODO */ }", "with { type: 'text' } /* TODO */"):
            code, report = scan("a.js", f"export {{ default as text }} from './a.js' {clause};\nfunction f() {{ return 1; }}\n")
            self.assertEqual((code, report["errors"]), (0, []), clause)
            self.assertEqual(report["summary"]["todo_comments"], 1, clause)

    def test_an_open_tag_is_an_error_in_tsx_and_a_type_assertion_in_ts(self):
        source = "function f() { return 1; }\nconst x = 1;\nconst view = <any>x;\n"
        code, report = scan("a.tsx", source)
        self.assertEqual((code, report["verdict"]), (2, "unverified"))
        code, report = scan("a.ts", source)
        self.assertEqual((code, report["errors"]), (0, []))
        self.assertNotIn("syntax_adaptations", report["files"][0])


if __name__ == "__main__":
    unittest.main()

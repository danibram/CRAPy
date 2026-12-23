# Purpose: Bound the memory and time CRAPy spends on small files with very long names or numbers.
# Invariants: Standard library and the built CLI only. The limits leave room for a debug build.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr072_cost.py -v
"""Scan small files that used to need hundreds of megabytes or many seconds."""

import json
import os
import resource
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"
MEGABYTE = 1 << 20 if sys.platform == "darwin" else 1 << 10


def scan(name, code, seconds=20):
    with tempfile.TemporaryDirectory() as folder:
        (Path(folder) / name).write_text(code)
        run = subprocess.run([CRAPY, name, "--json"], cwd=folder, capture_output=True, text=True, timeout=seconds)
    return run.returncode, json.loads(run.stdout)


class Cost(unittest.TestCase):
    def test_long_property_names_do_not_multiply(self):
        # The peak covers every child so far, so this order matters less than the limit.
        keys = ",".join(f"k{i}:0" for i in range(4096))
        code, _ = scan("a.js", 'const data = {"' + "a" * 65536 + '":{' + keys + "}};\nfunction f(){ return 1; }\n")
        self.assertEqual(code, 0)
        self.assertLess(resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss / MEGABYTE, 150)

    def test_a_long_number_as_a_key_is_quick(self):
        keys = ",".join(f"k{i}:0" for i in range(1000))
        code, _ = scan("a.js", "const {0x" + "f" * 4096 + "n: x} = {" + keys + "};\nfunction f(){ return x; }\n")
        self.assertEqual(code, 0)

    def test_a_docstring_in_parentheses_is_still_a_docstring(self):
        for body, lines in (('("documentation")', 1), ('(("documentation"))', 1), ('("documentation".strip())', 2),
                            ('("documentation",)', 2), ('(f"documentation")', 2), ('"documentation"', 1)):
            code, report = scan("a.py", f"def f():\n    {body}\n    return 1\n")
            self.assertEqual((code, report["files"][0]["functions"][0]["code_lines"]), (0, lines), body)


if __name__ == "__main__":
    unittest.main()

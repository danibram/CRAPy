# Purpose: Bound the cost of long and repeated property names, and treat equal names as equal.
# Invariants: Standard library, Git and the built CLI only. The limits leave room for a debug build.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr076_owners.py -v
"""Scan objects full of methods and compare owners whose names are written in different ways."""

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
GIT = ["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "core.hooksPath=/dev/null"]
BRANCH = "run(b) {{ if (b) {{ return {0}; }} else {{ return {0}; }} }}"


def scan(code, seconds):
    with tempfile.TemporaryDirectory() as folder:
        (Path(folder) / "a.js").write_text(code)
        run = subprocess.run([CRAPY, "a.js", "--json"], cwd=folder, capture_output=True, timeout=seconds)
    return run.returncode


def compare(before, after):
    with tempfile.TemporaryDirectory() as folder:
        source = Path(folder) / "a.js"
        source.write_text(before)
        for args in (["init", "-q"], ["add", "."], ["commit", "-qm", "base"]):
            subprocess.run([*GIT, *args], cwd=folder, check=True)
        source.write_text(after)
        run = subprocess.run([CRAPY, ".", "--diff", "--ratchet", "--json"], cwd=folder, capture_output=True, text=True)
    return run.returncode


class Owners(unittest.TestCase):
    def test_methods_share_a_long_owner_name(self):
        methods = ",".join(f"k{i}(){{}}" for i in range(4096))
        self.assertEqual(scan('const data = {"' + "a" * 65536 + '":{' + methods + "}};\n", 60), 0)
        peak = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss / (1 << 20 if sys.platform == "darwin" else 1 << 10)
        self.assertLess(peak, 200)

    def test_many_number_keys_are_read_once(self):
        count = 1024
        keys = ",".join(f"0x{16**124 + i:x}n: v{i}" for i in range(count))
        methods = ",".join(f"k{i}(){{}}" for i in range(count))
        self.assertEqual(scan("const {" + keys + "} = {" + methods + "};\n", 20), 0)

    def test_two_spellings_of_one_key_are_one_owner(self):
        for other in ('"slot"', "'slot'", '["slot"]', "sl\\u006ft", '"sl\\x6ft"'):
            before = f"const api = {{ slot: {{ {BRANCH.format(1)} }}, {other}: {{}} }};\n"
            after = f"const api = {{ {other}: {{}}, slot: {{ {BRANCH.format(2)} }} }};\n"
            self.assertEqual(compare(before, after), 2, other)
        before = f"const api = {{ slot: {{ {BRANCH.format(1)} }}, other: {{}} }};\n"
        after = f"const api = {{ other: {{}}, slot: {{ {BRANCH.format(2)} }} }};\n"
        self.assertEqual(compare(before, after), 0)
        self.assertEqual(compare(before.replace("slot", "1"), after.replace("slot", "0x1")), 0)

    def test_a_computed_key_is_not_its_text(self):
        before = f"const api = {{ slot: {{ {BRANCH.format(1)} }}, [slot]: {{}} }};\n"
        after = f"const api = {{ [slot]: {{}}, slot: {{ {BRANCH.format(2)} }} }};\n"
        self.assertEqual(compare(before, after), 0)


if __name__ == "__main__":
    unittest.main()

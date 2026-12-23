# Purpose: Protect the directory that a JavaScript path literal names at runtime.
# Invariants: Standard library and the built CLI only. Every scan uses a temporary directory.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr084_escapes.py -v
"""Scan computed paths with escaped separators and directory names."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"


def scan(call):
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        (root / "index.js").write_text(f"module.exports = function load(name) {{ return {call}; }};\n")
        (root / "rates/history").mkdir(parents=True)
        (root / "rates/yen.js").write_text("module.exports = function rate() { return 1; };\n")
        (root / "rates/history/euro.js").write_text("export function previous() { return 2; }\n")
        (root / "rates-old").mkdir()
        (root / "rates-old/peso.js").write_text("export function old() { return 3; }\n")
        run = subprocess.run([CRAPY, ".", "--context", "--json"], cwd=root, capture_output=True, text=True)
    return run.returncode, json.loads(run.stdout)


class Escapes(unittest.TestCase):
    def orphans(self, call):
        code, report = scan(call)
        self.assertEqual((code, report["errors"]), (0, []))
        return report["modules"].get("possible_orphans")

    def test_escaped_slashes_protect_the_loaded_directory(self):
        for call in (
            r"require(('./rates\/') + name)",
            r'import(((".\/rates/")) + name)',
            r"import(`.\/rates\/${name}.js`)",
        ):
            with self.subTest(call=call):
                self.assertEqual(self.orphans(call), ["rates-old/peso.js"])

    def test_character_escapes_in_a_directory_name(self):
        for call in (
            r"require(('./ra\x74es/') + name)",
            r'import(("./\u0072ates/") + name)',
        ):
            with self.subTest(call=call):
                self.assertEqual(self.orphans(call), ["rates-old/peso.js"])

    def test_plain_prefixes_limit_protection_to_their_subtree(self):
        for call, expected in (
            ("require(('./rates/') + name)", ["rates-old/peso.js"]),
            ("import(`./rates/history/${name}.js`)", ["rates-old/peso.js", "rates/yen.js"]),
            ("require(name)", None),
        ):
            with self.subTest(call=call):
                self.assertEqual(self.orphans(call), expected)

    def test_static_path_protects_only_the_named_module(self):
        self.assertEqual(self.orphans("require(('./rates/yen'))"), ["rates-old/peso.js", "rates/history/euro.js"])

    def test_unterminated_path_is_rejected(self):
        code, report = scan(r"require(('./rates\/) + name)")
        self.assertEqual((code, report["verdict"]), (2, "unverified"))
        self.assertRegex(" ".join(report["errors"]), r"index\.js: .*parser rejected")


if __name__ == "__main__":
    unittest.main()

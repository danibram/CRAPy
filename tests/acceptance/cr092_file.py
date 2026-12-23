# Purpose: Check that a comparison of a single file says to compare its folder.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr092_file.py -v
"""Pass a file, a folder and a missing path to --diff and read what CRAPy answers."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"
GIT = ["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "core.hooksPath=/dev/null"]


class SingleFile(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name).resolve() / "work"
        (self.root / "src/orders").mkdir(parents=True)
        (self.root / "src/orders/price.ts").write_text("export function price(x: number) { return x; }\n")
        (self.root / "main.ts").write_text("export function main() { return 1; }\n")
        for step in (["init", "-q"], ["add", "."], ["commit", "-qm", "base"]):
            subprocess.run([*GIT, *step], cwd=self.root, check=True)

    def crapy(self, *args, cwd="."):
        return subprocess.run([CRAPY, *args], cwd=self.root / cwd, capture_output=True, text=True)

    def test_a_file_names_the_folder_to_compare(self):
        for path, folder, cwd in (
            ("src/orders/price.ts", "src/orders", "."),
            ("main.ts", ".", "."),
            ("price.ts", ".", "src/orders"),
        ):
            for extra in ([], ["--ratchet"]):
                with self.subTest(path=path, cwd=cwd, extra=extra):
                    run = self.crapy(path, "--diff", *extra, cwd=cwd)
                    said = run.stdout + run.stderr
                    self.assertEqual(run.returncode, 2, said)
                    self.assertIn("Unverified", said)
                    self.assertIn(f"--diff compares folders and `{path}` is a file. Compare `{folder}` instead.", said)
                    self.assertNotIn("os error", said)

    def test_the_folder_it_names_works(self):
        for folder in ("src/orders", "."):
            run = self.crapy(folder, "--diff", "--ratchet")
            self.assertEqual(run.returncode, 0, run.stdout + run.stderr)

    def test_json_carries_the_same_message(self):
        run = self.crapy("src/orders/price.ts", "--diff", "--json")
        self.assertEqual(run.returncode, 2)
        report = json.loads(run.stdout)
        self.assertEqual(report["verdict"], "unverified")
        self.assertIn("Compare `src/orders` instead.", " ".join(report["errors"]))

    def test_a_missing_path_is_not_called_a_file(self):
        run = self.crapy("src/none.ts", "--diff")
        self.assertEqual(run.returncode, 2)
        self.assertNotIn("is a file", run.stdout + run.stderr)

    def test_a_scan_of_one_file_still_works(self):
        self.assertEqual(self.crapy("src/orders/price.ts").returncode, 0)

    def test_the_guide_explains_it(self):
        section = (ROOT / "docs/reference.md").read_text().split("## Compare with a base revision")[1].split("\n### ")[0]
        self.assertIn("--diff compares folders", section.replace("`", ""))


if __name__ == "__main__":
    unittest.main()

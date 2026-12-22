# Purpose: Check that the calibration study still runs and its guides name the release behind the numbers.
# Invariants: Standard library and the built example only. The study policy comes from its published report.
# Verify: cargo build --locked --example measure && python3 -I tests/acceptance/cr077_study.py -v
"""Read the header of the measuring tool and the commands in the study guides."""

import json
import os
import re
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MEASURE = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/examples/measure"


class Study(unittest.TestCase):
    def test_the_measuring_tool_announces_the_limits_of_the_study(self):
        published = json.loads((ROOT / "research/threshold-results.json").read_text())["header"]
        for args in ([], ["--experimental"]):
            run = subprocess.run([MEASURE, *args], input="", capture_output=True, text=True, check=True)
            self.assertEqual(json.loads(run.stdout), published)

    def test_the_guides_reproduce_the_numbers_from_their_release(self):
        for name, command in (("docs/scoring.md", "check_v2.py"), ("research/scoring-v3.md", "check_v3.py")):
            text = (ROOT / name).read_text()
            blocks = [block for block in re.findall(r"```sh\n(.*?)```", text, re.S) if command in block]
            self.assertTrue(blocks, name)
            for block in blocks:
                self.assertIn("v0.2.1", block, name)


if __name__ == "__main__":
    unittest.main()

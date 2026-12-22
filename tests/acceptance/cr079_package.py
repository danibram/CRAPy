# Purpose: Check that every packaged source finds the files it embeds.
# Invariants: Works offline, builds nothing and uploads nothing. The full package test is package.py.
# Verify: python3 -I tests/acceptance/cr079_package.py -v
"""Compare the files Cargo would upload with the files their sources embed."""

import os
import re
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


class Package(unittest.TestCase):
    def test_embedded_files_travel_with_their_source(self):
        env = os.environ | {"CARGO_NET_OFFLINE": "true"}
        run = subprocess.run(["cargo", "package", "--locked", "--list", "--allow-dirty"], cwd=ROOT, env=env, capture_output=True, text=True, check=True)
        names = set(run.stdout.split("\n"))
        self.assertIn("src/main.rs", names)
        found = 0
        for name in sorted(names):
            if name.endswith(".rs") and (ROOT / name).is_file():
                for target in re.findall(r'include_(?:str|bytes)!\(\s*"([^"]+)"', (ROOT / name).read_text()):
                    found += 1
                    path = os.path.normpath(os.path.join(os.path.dirname(name), target))
                    self.assertIn(path, names, name)
        self.assertGreater(found, 0)


if __name__ == "__main__":
    unittest.main()

# Purpose: Run the release workflow's package check, which tests the exact files Cargo would upload.
# Invariants: Works offline and uploads nothing. Tests that read guides or workflows stay in the repository.
# Verify: python3 -I tests/acceptance/package.py -v
"""Test the crate from its own package, as the release workflow does."""

import os
import re
import subprocess
import tarfile
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
REPOSITORY_ONLY = {"agent_docs", "compatibility", "default_docs", "git_action", "guide", "hints_output", "no_rules"}


class Package(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        folder = tempfile.TemporaryDirectory()
        cls.addClassCleanup(folder.cleanup)
        cls.work = Path(folder.name).resolve()
        env = os.environ | {"CARGO_NET_OFFLINE": "true"}
        run = subprocess.run(["cargo", "package", "--locked", "--no-verify", "--allow-dirty", "--target-dir", cls.work],
                             cwd=ROOT, env=env, capture_output=True, text=True)
        if run.returncode:
            raise AssertionError(run.stderr[-2000:])
        with tarfile.open(next((cls.work / "package").glob("*.crate"))) as crate:
            crate.extractall(cls.work, filter="data")
        cls.crate = next(path for path in cls.work.glob("crapy-*") if path.is_dir())
        # Cargo stamps packaged files with a fixed old date and would reuse test binaries built from other sources.
        for path in cls.crate.rglob("*"):
            os.utime(path)
        cls.names = {path.relative_to(cls.crate).as_posix() for path in cls.crate.rglob("*") if path.is_file()}

    def test_the_package_leaves_out_repository_checks_and_caches(self):
        self.assertFalse([name for name in self.names if "__pycache__" in name or name.endswith(".pyc")])
        self.assertFalse([name for name in self.names if name.startswith(("tests/acceptance/", "tests/contracts/"))])
        here = {path.stem for path in (ROOT / "tests").glob("*.rs")}
        packed = {Path(name).stem for name in self.names if re.fullmatch(r"tests/\w+\.rs", name)}
        self.assertEqual(here - packed, REPOSITORY_ONLY)

    def test_the_packaged_tests_pass_on_their_own(self):
        workflow = (ROOT / ".github/workflows/release.yml").read_text()
        self.assertIn("cargo test --locked --target-dir", workflow)
        env = os.environ | {"CARGO_NET_OFFLINE": "true"}
        run = subprocess.run(["cargo", "test", "--locked", "--no-fail-fast", "--target-dir", TARGET, "--manifest-path", self.crate / "Cargo.toml"],
                             cwd=ROOT, env=env, capture_output=True, text=True)
        failed = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", run.stdout, re.M)))
        self.assertEqual((run.returncode, failed), (0, []), run.stderr[-1500:])
        results = re.findall(r"^test result: ok\. (\d+) passed; 0 failed; (\d+) ignored", run.stdout, re.M)
        self.assertGreater(sum(int(passed) for passed, _ in results), 300)
        self.assertEqual({ignored for _, ignored in results}, {"0"})


if __name__ == "__main__":
    unittest.main()

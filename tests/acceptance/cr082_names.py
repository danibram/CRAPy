# Purpose: Check that a long class name is not copied for each method.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr082_names.py -v
"""Compare the memory of a short and a long class name."""

import json
import os
import subprocess
import sys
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


MEASURE = "import resource,subprocess,sys;run=subprocess.run(sys.argv[1:],stdout=subprocess.DEVNULL);use=resource.getrusage(resource.RUSAGE_CHILDREN);print(run.returncode,use.ru_maxrss,use.ru_utime+use.ru_stime)"


class Growth(Repository):
    def cost(self, code):
        self.write("a.js", code)
        run = subprocess.run([sys.executable, "-I", "-c", MEASURE, str(CRAPY), "a.js", "--json"], cwd=self.root, capture_output=True, text=True, check=True)
        status, memory, cpu = run.stdout.split()
        self.assertEqual(status, "0")
        return int(memory) / (1 if sys.platform == "darwin" else 1 / 1024) / 1e6, float(cpu)

    def test_a_long_class_name_is_kept_once(self):
        methods = " ".join(f"m{n}(){{}}" for n in range(2048))
        short, long = (self.cost("class " + "a" * size + " {" + methods + "}\n")[0] for size in (1, 65536))
        self.assertLess(long - short, 25)


if __name__ == "__main__":
    unittest.main()

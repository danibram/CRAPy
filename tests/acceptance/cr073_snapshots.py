# Purpose: Check that the copies CRAPy compares are private, complete and small.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr073_snapshots.py -v
"""Inspect the temporary copies, submodules and memory of a comparison."""

import json
import os
import subprocess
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


F = "function f(x) { return x; }\n"
BAD = "function g(x) { if (x) { return 1; } else { return 1; } }\n"


class Snapshots(Repository):
    def test_the_copies_are_private(self):
        self.write("f.js", F).chmod(0o600)
        self.commit()
        temporary = self.root.parent / "temporary"
        temporary.mkdir()
        pipe = self.root.parent / "base.info"
        os.mkfifo(pipe)
        old = os.umask(0o022)
        self.addCleanup(os.umask, old)
        process = subprocess.Popen([CRAPY, ".", "--diff", "--base-coverage", pipe], cwd=self.root,
                                   env=os.environ | {"TMPDIR": str(temporary)}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        # Opening the pipe waits until CRAPy reads the report, when both copies exist.
        with open(pipe, "w") as report:
            modes = {path: path.stat().st_mode & 0o077 for path in temporary.iterdir()}
            report.write("SF:f.js\nDA:1,1\nend_of_record\n")
        process.wait()
        self.assertEqual(list(modes.values()), [0])
        self.assertEqual(list(temporary.iterdir()), [])

    def test_a_submodule_is_not_new_code(self):
        module = self.root.parent / "module"
        module.mkdir()
        (module / "g.js").write_text(BAD)
        for args in (["init", "-q"], ["add", "."], ["commit", "-qm", "module"]):
            self.git(*args, cwd=module)
        self.write("f.js", F)
        self.git("submodule", "add", "-q", str(module), "libs/module")
        self.commit()
        code, change = self.report(".", "--diff", "--ratchet")
        self.assertEqual((code, change["comparison"]["changes"]), (0, []))
        self.assertEqual([file["path"] for file in change["candidate"]["files"]], ["f.js"])
        self.write("libs/own.js", BAD)
        self.assertEqual(self.report(".", "--diff", "--ratchet")[0], 1)
        # The submodule is still a repository people can check from inside.
        run = subprocess.run([CRAPY, ".", "--diff", "--ratchet"], cwd=self.root / "libs/module", capture_output=True)
        self.assertEqual(run.returncode, 0)

    def peak(self, *args):
        """Exit code and peak memory in megabytes of one run."""
        process = subprocess.Popen([CRAPY, *args], cwd=self.root, stdout=subprocess.DEVNULL)
        _, status, usage = os.wait4(process.pid, 0)
        process.returncode = os.waitstatus_to_exitcode(status)
        return process.returncode, usage.ru_maxrss / (1 << 20 if os.uname().sysname == "Darwin" else 1 << 10)

    def test_repeated_callbacks_do_not_multiply(self):
        self.write("calls.ts", "call(() => 1);\n" * 4096)
        self.write("f.js", F)
        self.commit()
        code, memory = self.peak(".", "--diff", "--ratchet")
        self.assertEqual(code, 0)
        self.assertLess(memory, 200)
        self.write("f.js", F.replace("return x", "return x + 1"))
        code, memory = self.peak(".", "--diff", "--ratchet")
        self.assertEqual(code, 0)
        self.assertLess(memory, 200)
        self.write("calls.ts", "call(() => 1);\n" * 4095 + "call(() => 2);\n")
        self.assertLess(self.peak(".", "--diff", "--ratchet")[1], 300)


if __name__ == "__main__":
    unittest.main()

# Purpose: Check that doubts about a match are short sentences, also when thousands of functions look alike.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr075_ambiguity.py -v
"""Compare callbacks without names and read the errors."""

import json
import os
import subprocess
import sys
import tempfile
import threading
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


CALL = "call(() => {});\n"


class Ambiguity(Repository):
    def change(self, name, before, after):
        self.write(name, before)
        self.commit()
        self.write(name, after)

    def check(self, sentences):
        self.assertEqual(len(sentences), 4)
        base = next(line for line in sentences if line.startswith("a.js:1") and "in the base has" in line)
        for part in ("2", "candidate", "a.js:2"):
            self.assertIn(part, base)
        for line in sentences:
            self.assertLess(len(line), 300)
            self.assertNotRegex(line, r"[{}]|None|Some\(|\\\"")

    def test_a_doubt_names_the_places_and_nothing_internal(self):
        self.change("a.js", "call((x) => 1);\ncall((x) => 2);\n", "call((x) => 3);\ncall((x) => 4);\n")
        code, change = self.report(".", "--diff", "--ratchet")
        self.assertEqual((code, change["errors"]), (0, []))
        self.check(change["comparison"]["unmatched"])

    def test_a_doubt_that_blocks_is_an_error_with_the_same_words(self):
        body = "if (x) { return %d; } else { return %d; }"
        self.change("a.js", *("".join(f"call((x) => {{ {body % (n, n)} }});\n" for n in side) for side in ((1, 2), (3, 4))))
        code, change = self.report(".", "--diff", "--ratchet")
        self.assertEqual((code, len(change["errors"])), (2, 2))
        self.assertEqual(change["errors"], change["comparison"]["errors"])
        self.check(change["comparison"]["unmatched"] + change["errors"])
        text = self.crapy(".", "--diff", "--ratchet").stdout
        for error in change["errors"]:
            self.assertIn("Unverified  " + error, text)

    def test_other_errors_are_sentences_too(self):
        self.change("a.js", "function f() { return 1; }\n", "function f( { return 1; }\n")
        code, change = self.report(".", "--diff")
        self.assertEqual(code, 2)
        error = next(error for error in change["errors"] if "a.js" in error)
        self.assertIn("candidate", error)
        self.assertNotRegex(error, r"Scan \{|side:")

    def test_many_changed_callbacks_stay_small_and_quick(self):
        count = 4096
        self.change("calls.ts", CALL.format("1") * count, CALL.format("2") * count)
        process = subprocess.Popen([CRAPY, ".", "--diff", "--ratchet", "--json"], cwd=self.root, stdout=subprocess.PIPE)
        self.addCleanup(process.kill)
        timer = threading.Timer(60, process.kill)
        timer.start()
        output = process.stdout.read()
        process.stdout.close()
        _, status, usage = os.wait4(process.pid, 0)
        timer.cancel()
        process.returncode = os.waitstatus_to_exitcode(status)
        megabytes = usage.ru_maxrss / (1 << 20 if sys.platform == "darwin" else 1 << 10)
        self.assertEqual(process.returncode, 0)
        report = json.loads(output)
        unmatched = report["comparison"]["unmatched"]
        self.assertEqual((report["errors"], len(unmatched)), ([], 2 * count))
        self.assertTrue(all(str(count) in line for line in unmatched))
        self.assertLess(sum(map(len, unmatched)) / len(unmatched), 600)
        self.assertLess(megabytes, 400)

    def test_an_error_keeps_its_exit_code_when_both_pipes_close(self):
        self.write("a.js", "function f() { return 1; }\n")
        self.commit()
        for args in ([".", "--diff=nothing"], ["--config", "missing.toml", "."]):
            reader, writer = os.pipe()
            os.close(reader)
            code = subprocess.call([CRAPY, *args], cwd=self.root, stdout=writer, stderr=writer)
            os.close(writer)
            self.assertEqual(code, 2, args)


if __name__ == "__main__":
    unittest.main()

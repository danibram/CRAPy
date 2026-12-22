# Purpose: Check that the spelling of a method key does not change its identity.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr082_keys.py -v
"""Compare edits that quote or unquote a method key."""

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


RUN = "{run(b) {if (b) return %d; else return %d;}}"


class Owners(Repository):
    def verdict(self, before, after):
        self.write("a.js", before)
        self.commit()
        self.write("a.js", after)
        code, change = self.report(".", "--diff", "--ratchet")
        return code, change["errors"]

    def edit(self, template):
        return tuple(template.replace("RUN", RUN % (n, n)) for n in (1, 2))

    def test_the_spelling_of_a_method_key_does_not_matter(self):
        body = "(b) {if (b) return %d; else return %d;}"
        for wrap in ("const api = {%s};", "class Api {%s}", "class Api { static %s}"):
            for old, new in (("slot", "'slot'"), ('"slot"', "slot"), ("slot", "['slot']")):
                with self.subTest(wrap=wrap, old=old, new=new):
                    self.assertEqual(self.verdict(wrap % (old + body % (1, 1)), wrap % (new + body % (2, 2))), (0, []))

    def test_different_method_keys_stay_different(self):
        body = "(b) {if (b) return %d; else return %d;}"
        self.assertEqual(self.verdict("const api = {slot%s};" % (body % (1, 1)), "const api = {'other'%s};" % (body % (2, 2)))[0], 1)


if __name__ == "__main__":
    unittest.main()

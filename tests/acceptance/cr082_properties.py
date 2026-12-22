# Purpose: Check that shorthand properties and the prototype setter count as JavaScript counts them.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr082_properties.py -v
"""Compare edits of objects that define a property twice."""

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

    def test_a_shorthand_property_is_a_second_owner(self):
        for short in ("slot", "slot: slot", "'slot': slot", "['slot']: slot"):
            with self.subTest(short=short):
                before, after = "const slot = {}; const api = {slot: RUN, %s};" % short, "const slot = {}; const api = {%s, slot: RUN};" % short
                code, errors = self.verdict(self.edit(before)[0], self.edit(after)[1])
                self.assertEqual(code, 2)
                self.assertIn("run", str(errors))

    def test_other_shorthand_properties_do_not_matter(self):
        before, after = self.edit("const other = {}; const api = {slot: RUN, other};")
        self.assertEqual(self.verdict(before, after), (0, []))

    def test_the_prototype_setter_is_not_a_property(self):
        for setter in ("__proto__: null", "'__proto__': null"):
            with self.subTest(setter=setter):
                before, after = self.edit("const api = {%s, ['__proto__']: RUN};" % setter)
                self.assertEqual(self.verdict(before, after), (0, []))

    def test_two_real_proto_properties_are_ambiguous(self):
        before, after = self.edit("const __proto__ = {}; const api = {__proto__, ['__proto__']: RUN};")
        self.assertEqual(self.verdict(before, after)[0], 2)


if __name__ == "__main__":
    unittest.main()

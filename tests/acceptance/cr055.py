# Purpose: Check that every place that names the version agrees on the release candidate.
# Invariants: Standard library and local files only. Links to published 0.2.1 files stay until 1.0.0 exists.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr055.py -v
"""Check the version of the release candidate across Cargo, the lockfile, the Action and the guides."""

import os
import re
import subprocess
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BUILT = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "debug"
VERSION, PUBLISHED = "1.0.0", "0.2.1"
BACK = "## Go back to an earlier version\n"


def read(name):
    return (ROOT / name).read_text()


def pins(text):
    return re.findall(r"(?:install-crapy\.sh |\$version = '|CRAPy `)v(\d+\.\d+\.\d+)", text)


class Candidate(unittest.TestCase):
    def test_cargo_the_lockfile_and_both_commands_agree(self):
        self.assertEqual(tomllib.loads(read("Cargo.toml"))["package"]["version"], VERSION)
        locked = [p["version"] for p in tomllib.loads(read("Cargo.lock"))["package"] if p["name"] == "crapy"]
        self.assertEqual(locked, [VERSION])
        for name in ("crapy", "cargo-crapy"):
            run = subprocess.run([BUILT / name, "--version"], capture_output=True, text=True, check=True)
            self.assertEqual(run.stdout.strip(), f"CRAPy {VERSION}")

    def test_the_action_installs_the_version_in_cargo(self):
        command = re.search(r"version=\$\((awk .*)\)\n", read("action.yml"))[1]
        run = subprocess.run(["sh", "-c", command], env=os.environ | {"GITHUB_ACTION_PATH": str(ROOT)}, capture_output=True, text=True, check=True)
        self.assertEqual(run.stdout.strip(), f"v{VERSION}")
        self.assertIn('install.sh" "$version"', read("action.yml"))

    def test_the_guides_install_the_candidate(self):
        self.assertEqual(pins(read("README.md")), [VERSION] * 2)
        self.assertEqual(set(pins(read("docs/es.md"))), {VERSION})
        before, after = read("docs/releases.md").split(BACK)
        back, rest = after.split("\n## ", 1)
        self.assertEqual(pins(before), [VERSION] * 2)
        self.assertEqual(set(pins(back)), {PUBLISHED})
        self.assertEqual(pins(rest), [])

    def test_formula_uses_the_published_or_cargo_version(self):
        formula = read("packaging/homebrew/crapy.rb")
        cargo = tomllib.loads(read("Cargo.toml"))["package"]["version"]
        versions = re.findall(r'^\s*version\s+"([^"]+)"', formula, re.M)
        self.assertEqual(len(versions), 1)
        self.assertIn(versions[0], {PUBLISHED, cargo})

    def test_links_to_published_files_wait_for_the_release(self):
        self.assertIn(f"install.sh v{PUBLISHED}", read(".github/workflows/demo.yml"))
        steps = read("docs/releases.md").split("## Publish a version\n")[1]
        self.assertIn("packaging/homebrew/crapy.rb", steps)

    def test_the_guide_states_the_limits_of_the_evidence(self):
        text = read("README.md")
        self.assertIn("research/release-confirmation.md", text)
        paragraph = next(p for p in text.split("\n\n") if "research/release-confirmation.md" in p)
        for word in ("JavaScript", "73 of 100", "maintainab"):
            self.assertIn(word, paragraph)

    def test_the_confirmation_still_holds_for_this_version(self):
        text = read("research/release-confirmation.md")
        section = re.search(r"^## Later changes\n(.*?)(?=^## )", text, re.M | re.S)
        self.assertIsNotNone(section)
        for word in ("1.0.0", "100", "57,151", "31", "19"):
            self.assertIn(word, section[1])


if __name__ == "__main__":
    unittest.main()

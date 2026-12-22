# Purpose: Rehearse a release, a rejected download and the return to the previous version without publishing.
# Invariants: Standard library and local files only; a fake curl serves the archives and nothing is uploaded.
#   Set CRAPY_PREVIOUS to a folder with the real 0.2.1 binaries to rehearse with them.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr054.py -v
"""Check the release plan, the installer and the documented way back."""

import hashlib
import os
import platform
import re
import subprocess
import tarfile
import tempfile
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BUILT = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "debug"
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]
PREVIOUS = "0.2.1"
WORKFLOW = (ROOT / ".github/workflows/release.yml").read_text()
GUIDE = (ROOT / "docs/releases.md").read_text()
UNIX = {"x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu", "x86_64-apple-darwin", "aarch64-apple-darwin"}
WINDOWS = "x86_64-pc-windows-msvc"
CURL = """#!/bin/sh
while [ $# -gt 0 ]; do
  case "$1" in -o) out=$2; shift ;; http*) url=$1 ;; esac
  shift
done
case "$url" in
  */latest/download/*) from=latest ;;
  *) from=$(basename "$(dirname "$url")") ;;
esac
cp "$RELEASES/$from/$(basename "$url")" "$out"
"""


def target():
    machine = {"arm64": "aarch64", "aarch64": "aarch64", "x86_64": "x86_64"}[platform.machine()]
    return machine + ("-apple-darwin" if platform.system() == "Darwin" else "-unknown-linux-gnu")


def job(name):
    return re.search(rf"^  {name}:\n(.*?)(?=^  \S|\Z)", WORKFLOW, re.M | re.S)[1]


class Installer(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        self.tools, self.releases, self.home = (self.folder / name for name in ("tools", "releases", "bin"))
        self.tools.mkdir()
        (self.tools / "curl").write_text(CURL)
        (self.tools / "curl").chmod(0o755)
        self.publish("latest", VERSION, BUILT)

    def publish(self, folder, version, binaries):
        place = self.releases / folder
        place.mkdir(parents=True)
        archive = place / f"crapy-v{version}-{target()}.tar.gz"
        with tarfile.open(archive, "w:gz", compresslevel=1) as tar:
            for name in ("crapy", "cargo-crapy"):
                tar.add(binaries / name, name)
            tar.add(ROOT / "LICENSE", "LICENSE")
        (place / "SHA256SUMS").write_text(f"{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}\n")
        return archive

    def previous(self):
        """The version people go back to, or a stand-in that only knows its number."""
        if folder := os.environ.get("CRAPY_PREVIOUS"):
            return Path(folder)
        fake = self.folder / "previous"
        fake.mkdir()
        for name in ("crapy", "cargo-crapy"):
            (fake / name).write_text(f"#!/bin/sh\necho CRAPy {PREVIOUS}\n")
            (fake / name).chmod(0o755)
        return fake

    def install(self, *version):
        env = {"PATH": f"{self.tools}:/usr/bin:/bin", "RELEASES": str(self.releases), "HOME": str(self.folder), "CRAPY_BIN_DIR": str(self.home)}
        return subprocess.run(["sh", ROOT / "install.sh", *version], env=env, capture_output=True, text=True)

    def version(self):
        return [subprocess.run([self.home / name, "--version"], capture_output=True, text=True).stdout.strip() for name in ("crapy", "cargo-crapy")]

    def test_a_release_installs_and_the_previous_one_comes_back(self):
        self.publish("v" + PREVIOUS, PREVIOUS, self.previous())
        run = self.install()
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(self.version(), [f"CRAPy {VERSION}"] * 2)
        run = self.install("v" + PREVIOUS)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(self.version(), [f"CRAPy {PREVIOUS}"] * 2)

    def test_a_damaged_archive_keeps_the_installed_version(self):
        self.assertEqual(self.install().returncode, 0)
        before = [(self.home / name).read_bytes() for name in ("crapy", "cargo-crapy")]
        archive = next((self.releases / "latest").glob("*.tar.gz"))
        archive.write_bytes(archive.read_bytes() + b"x")
        self.assertNotEqual(self.install().returncode, 0)
        self.assertEqual([(self.home / name).read_bytes() for name in ("crapy", "cargo-crapy")], before)


class Plan(unittest.TestCase):
    def test_the_workflow_builds_what_the_installers_ask_for(self):
        built = set(re.findall(r"target: ([\w-]+)}", job("build")))
        self.assertEqual(built, UNIX | {WINDOWS})
        self.assertEqual(set(re.findall(r"target=([\w-]+)", (ROOT / "install.sh").read_text())), UNIX)
        self.assertIn(f"crapy-$version-{WINDOWS}.zip", GUIDE)
        self.assertIn("[[ ${#files[@]} == 5 ]]", job("publish"))

    def test_nothing_is_published_before_the_checks(self):
        self.assertRegex(WORKFLOW, r"check_only:\n(?: {8}.*\n)*? {8}default: true")
        self.assertIn("if: github.event_name == 'push' || !inputs.check_only", job("build"))
        self.assertIn("needs: [package, build]", job("publish-crate"))
        self.assertIn("needs: [version, build, publish-crate]", job("publish"))
        for name in ("publish-crate", "publish"):
            self.assertNotRegex(job(name), r"(?m)^    if:")
        uploads = [name for name in ("version", "package", "build", "check-publisher", "publish-crate", "publish")
                   if re.search(r"cargo publish(?!.*--dry-run)|gh release create", job(name))]
        self.assertEqual(uploads, ["publish-crate", "publish"])
        for action in re.findall(r"uses: (\S+)", WORKFLOW):
            self.assertRegex(action, r"@[0-9a-f]{40}$")

    def test_the_package_holds_the_code_and_no_studies(self):
        run = subprocess.run(["cargo", "package", "--list", "--locked", "--offline", "--allow-dirty"], cwd=ROOT, capture_output=True, text=True)
        self.assertEqual(run.returncode, 0, run.stderr)
        files = run.stdout.splitlines()
        for name in ("Cargo.lock", "LICENSE", "docs/crate.md", "src/main.rs", "src/bin/cargo-crapy.rs"):
            self.assertIn(name, files)
        self.assertFalse([name for name in files if name.startswith(("research/", ".github/", ".wuwei/", "target/"))])

    def test_the_guide_says_how_to_go_back_and_what_stays(self):
        section = re.search(r"^## Go back to an earlier version\n(.*?)(?=^## |\Z)", GUIDE, re.M | re.S)
        self.assertIsNotNone(section)
        for words in (f"sh install-crapy.sh v{PREVIOUS}", f"cargo install crapy --locked --version {PREVIOUS} --force",
                      "code_lines_min_cognitive", "hints", "exit 2"):
            self.assertIn(words, section[1])
        publishing = re.search(r"^## Publish a version\n(.*?)(?=^## |\Z)", GUIDE, re.M | re.S)[1]
        for words in ("cargo yank", "cannot be overwritten", "action-v"):
            self.assertIn(words, publishing)


if __name__ == "__main__":
    unittest.main()

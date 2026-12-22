# Purpose: Check the release archives and checksums in the current Homebrew formula.
# Invariants: Each macOS and Linux archive has a distinct SHA-256. Only 0.2.1 has pinned sums.
# Verify: python3 -I tests/acceptance/homebrew.py

import re
import runpy
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
TRIAL = runpy.run_path(str(HERE / "cr019.py"))
FORMULA = ROOT / "packaging/homebrew/crapy.rb"
DOWNLOAD = "https://github.com/danibram/CRAPy/releases/download"


def read_archives(text):
    directives = re.findall(r"^\s*(url|sha256)\b", text, re.M)
    pairs = re.findall(
        r'^\s*url\s+"([^"\n]+)"\s*\n\s*sha256\s+"([0-9a-fA-F]{64})"\s*$',
        text,
        re.M,
    )
    if directives != ["url", "sha256"] * 4 or len(pairs) != 4:
        raise ValueError("Expected four archive URLs with 64-digit hexadecimal SHA-256 checksums")
    archives = {url: digest.lower() for url, digest in pairs}
    if len(set(archives.values())) != 4:
        raise ValueError("Each archive needs a distinct SHA-256 checksum")
    return archives


def verify_formula(text):
    versions = re.findall(r'^\s*version\s+"([0-9]+\.[0-9]+\.[0-9]+)"\s*$', text, re.M)
    if len(versions) != 1:
        raise ValueError("Expected one formula version in MAJOR.MINOR.PATCH form")
    release = "v" + versions[0]
    archives = read_archives(text)
    for pinned in TRIAL["UNIX"]:
        name = pinned.replace(TRIAL["RELEASE"], release)
        url = f"{DOWNLOAD}/{release}/{name}"
        if url not in archives:
            raise ValueError(f"Missing archive {url}")
        if release == TRIAL["RELEASE"] and archives[url] != TRIAL["SUMS"][name]:
            raise ValueError(f"{name} differs from the published SHA256SUMS")


class Formula(unittest.TestCase):
    def test_current_formula(self):
        verify_formula(FORMULA.read_text())

    def test_new_releases_need_distinct_checksums(self):
        text = (ROOT / TRIAL["FORMULA"]).read_text().replace("0.2.1", "1.0.0")
        first, second = re.findall(r'sha256 "(\w+)"', text)[:2]
        verify_formula(text.replace(first, "0" * 64))
        with self.assertRaises(ValueError):
            verify_formula(text.replace(first, second))

    def test_published_checksums_match_their_archives(self):
        text = (ROOT / TRIAL["FORMULA"]).read_text()
        first = TRIAL["SUMS"][TRIAL["UNIX"][0]]
        with self.assertRaises(ValueError):
            verify_formula(text.replace(first, "0" * 64))


if __name__ == "__main__":
    unittest.main()

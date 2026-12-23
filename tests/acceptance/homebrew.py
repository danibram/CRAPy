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
TARGETS = {
    ("on_macos", "on_arm"): "aarch64-apple-darwin",
    ("on_macos", "on_intel"): "x86_64-apple-darwin",
    ("on_linux", "on_arm"): "aarch64-unknown-linux-gnu",
    ("on_linux", "on_intel"): "x86_64-unknown-linux-gnu",
}


def archive_targets(text):
    blocks = []
    for raw in text.splitlines():
        line = raw.partition("#")[0].strip()
        if block := re.fullmatch(r"(on_\w+)\s+do", line):
            blocks.append(block[1])
        elif line == "end" and blocks:
            blocks.pop()
        elif re.match(r"url\b", line):
            target = TARGETS.get(tuple(blocks))
            if not target:
                raise ValueError(f"Expected OS and processor blocks around {line}")
            yield target


def read_archives(text):
    directives = re.findall(r"^\s*(url|sha256)\b", text, re.M)
    pairs = re.findall(
        r'^\s*url\s+"([^"\n]+)"\s*\n\s*sha256\s+"([0-9a-fA-F]{64})"\s*$',
        text,
        re.M,
    )
    if directives != ["url", "sha256"] * 4 or len(pairs) != 4:
        raise ValueError("Expected four archive URLs with 64-digit hexadecimal SHA-256 checksums")
    archives = {}
    for (url, digest), target in zip(pairs, archive_targets(text), strict=True):
        if not url.endswith(f"-{target}.tar.gz"):
            raise ValueError(f"Expected an archive for {target}, got {url}")
        archives[url] = digest.lower()
    if len(set(archives.values())) != 4:
        raise ValueError("Each archive needs a distinct SHA-256 checksum")
    return archives


def formula_block(text, header):
    match = re.search(rf"^\s*{re.escape(header)}\s*$(.*?)^\s*end\b", text, re.M | re.S)
    if not match:
        raise ValueError(f"Missing formula block {header}")
    return re.sub(r"^\s*#.*$", "", match[1], flags=re.M)


def verify_recipe(text):
    if not re.search(r'^\s*license\s+"MIT"\s*$', text, re.M):
        raise ValueError("Expected the MIT license")
    install = formula_block(text, "def install")
    calls = re.findall(r"^\s*bin\.install\s+([^#\n]+)", install, re.M)
    commands = {arg.strip() for call in calls for arg in call.split(",")}
    if not {'"crapy"', '"cargo-crapy"'} <= commands:
        raise ValueError("Expected bin.install to install crapy and cargo-crapy")
    if 'shell_output("#{bin}/crapy --version")' not in formula_block(text, "test do"):
        raise ValueError("Expected the formula test to run crapy --version")


def verify_formula(text):
    verify_recipe(text)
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
        if release != TRIAL["RELEASE"] and archives[url] in TRIAL["SUMS"].values():
            raise ValueError(f"{name} reuses a checksum from {TRIAL['RELEASE']}")


def next_formula(published):
    text = published.replace("0.2.1", "1.0.0")
    for index, digest in enumerate(re.findall(r'sha256 "(\w+)"', published), 1):
        text = text.replace(digest, f"{index:064x}")
    return text


class Formula(unittest.TestCase):
    def test_current_formula(self):
        verify_formula(FORMULA.read_text())

    def test_new_releases_need_distinct_checksums(self):
        text = next_formula((ROOT / TRIAL["FORMULA"]).read_text())
        first, second = re.findall(r'sha256 "(\w+)"', text)[:2]
        verify_formula(text)
        with self.assertRaises(ValueError):
            verify_formula(text.replace(first, second))

    def test_new_releases_reject_any_published_checksum(self):
        text = next_formula((ROOT / TRIAL["FORMULA"]).read_text())
        first = re.search(r'sha256 "(\w+)"', text)[1]
        for name, digest in TRIAL["SUMS"].items():
            with self.subTest(archive=name), self.assertRaises(ValueError):
                verify_formula(text.replace(first, digest.upper()))

    def test_published_checksums_match_their_archives(self):
        text = (ROOT / TRIAL["FORMULA"]).read_text()
        first = TRIAL["SUMS"][TRIAL["UNIX"][0]]
        with self.assertRaises(ValueError):
            verify_formula(text.replace(first, "0" * 64))


if __name__ == "__main__":
    unittest.main()

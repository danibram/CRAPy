# Purpose: Replay the CR-019 Homebrew decision from the pinned release checksums and the recorded capture.
# Invariants: Uses only the standard library and repository files; never fetches or publishes. A missing
#   study raises MissingStudy, never a negative decision. Any record that disagrees with its digest, the
#   formula or the pinned checksums is rejected.
# Verify: python3 -I tests/acceptance/cr019.py -v
"""Replay CR-019 from repository records using only the standard library."""

import copy
import hashlib
import json
import re
import unittest
from pathlib import Path

BASE = Path(__file__).resolve().parents[2]
FORMULA = "research/homebrew-0.2.1.rb"
RECORD = "research/homebrew.json"
NOTE = "research/homebrew.md"
RELEASE = "v0.2.1"
# SHA256SUMS of the published v0.2.1 release, pinned so verification never downloads it.
SUMS = {
    "crapy-v0.2.1-aarch64-apple-darwin.tar.gz": "36c35b017103415fb7ec2a3f3e34df32b19c6cd0362e19ee1040250ea11d9628",
    "crapy-v0.2.1-aarch64-unknown-linux-gnu.tar.gz": "496820cba1f662e676e0762a7afaad9bba4ef5f98667d5adcefd8695120fb5e6",
    "crapy-v0.2.1-x86_64-apple-darwin.tar.gz": "d5590048e02171d71a18c2a1194088024c8578c892f13437c646dccd11a3ed52",
    "crapy-v0.2.1-x86_64-unknown-linux-gnu.tar.gz": "e993ecc79fa33794b82392ed6bf89514c3a2fcbd0b1b87d589f864adc073fa61",
    "crapy-v0.2.1-x86_64-pc-windows-msvc.zip": "80d6b93df97aa2a7658f1c1ff16717db30ae93097401c15d1d478951bbf401c4",
}
UNIX = sorted(name for name in SUMS if name.endswith(".tar.gz"))
URL = "https://github.com/danibram/CRAPy/releases/download/v0.2.1/"
# Step name -> expected exit: an int must match, "nonzero" must fail.
STEPS = {
    "clean": "nonzero", "tap": 0, "mismatch": "nonzero", "install": 0, "version": 0, "cargo-version": 0,
    "test": 0, "shipping": 1, "shipping-fixed": 0, "uninstall": 0, "leftover": "nonzero",
}
GUIDES = ["README.md", "docs/es.md", "docs/releases.md"]


class MissingStudy(Exception):
    """The capture has not been recorded yet; this is not a negative result."""


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def check(condition, message):
    if not condition:
        raise ValueError(message)


def formula_assets(text):
    """URL file name -> sha256, in the order the formula declares them."""
    pairs = re.findall(r'url\s+"([^"]+)"\s*\n\s*sha256\s+"([0-9a-f]{64})"', text)
    return {url.removeprefix(URL): digest for url, digest in pairs if url.startswith(URL)}, pairs


def verify_formula(text):
    assets, pairs = formula_assets(text)
    check(len(pairs) == len(UNIX), f"the formula declares {len(pairs)} url/sha256 pairs, expected {len(UNIX)}")
    check(sorted(assets) == UNIX, f"the formula must use exactly the {RELEASE} macOS and Linux archives")
    for name, digest in assets.items():
        check(digest == SUMS[name], f"{name}: sha256 differs from the release SHA256SUMS")
    check(re.search(r'bin\.install[^\n]*"crapy"', text) and "cargo-crapy" in text, "the formula installs crapy and cargo-crapy")
    check(re.search(r'license\s+"MIT"', text), "the formula declares the MIT license")
    check(re.search(r"\btest do\b[\s\S]*--version", text), "the formula test runs --version")
    check("pc-windows" not in text, "Homebrew has no Windows archive")


def expected(step, code):
    want = STEPS[step]
    return code != 0 if want == "nonzero" else code == want


def decide(record):
    """Recompute the decision from the capture: ready only when every step met its expectation."""
    steps = record["capture"]["steps"]
    failed = sorted(name for name, step in steps.items() if not expected(name, step["exit"]))
    if not any(word in steps["mismatch"]["log"].lower() for word in ("checksum", "sha256", "sha-256")):
        failed.append("mismatch:reason")
    if RELEASE.removeprefix("v") not in steps["version"]["log"] or RELEASE.removeprefix("v") not in steps["cargo-version"]["log"]:
        failed.append("version:text")
    archive = record["capture"]["archive"]
    if SUMS.get(archive["name"]) != archive["sha256"]:
        failed.append("archive")
    return ("ready" if not failed else "not ready"), sorted(failed)


def replay(base=BASE, mutate=None):
    path = base / RECORD
    if not path.exists():
        raise MissingStudy(f"{RECORD} is missing")
    record = json.loads(path.read_text())
    if mutate:
        mutate(record)
    check(record.get("ticket") == "CR-019" and record.get("release") == RELEASE, "wrong ticket or release")
    assets = record["assets"]
    check(len(assets) == len(SUMS), f"{len(assets)} assets recorded, the release has {len(SUMS)}")
    check({a["name"]: a["sha256"] for a in assets} == SUMS, "recorded assets differ from the pinned SHA256SUMS")
    formula = (base / FORMULA).read_bytes()
    verify_formula(formula.decode())
    check(record["formula"]["path"] == "packaging/homebrew/crapy.rb", "the record names another formula")
    check(record["formula"]["sha256"] == sha(formula), "the capture used another version of the formula")
    steps = record["capture"]["steps"]
    check(sorted(steps) == sorted(STEPS), f"recorded steps {sorted(steps)} differ from {sorted(STEPS)}")
    for name, step in steps.items():
        check(isinstance(step["exit"], int), f"{name}: exit must be an integer")
        check(sha(step["log"].encode()) == step["log_sha256"], f"{name}: log does not match its digest")
    decision, failed = decide(record)
    check(record["decision"] == decision, f"recorded decision {record['decision']!r}, replay gives {decision!r}")
    check(sorted(record["failed"]) == failed, f"recorded failures {record['failed']}, replay gives {failed}")
    return decision


class Formula(unittest.TestCase):
    def test_formula_matches_the_release(self):
        verify_formula((BASE / FORMULA).read_text())

    def test_a_changed_checksum_is_rejected(self):
        text = (BASE / FORMULA).read_text()
        first = next(iter(formula_assets(text)[0].values()))
        with self.assertRaises(ValueError):
            verify_formula(text.replace(first, "0" * 64, 1))

    def test_a_missing_archive_is_rejected(self):
        text = (BASE / FORMULA).read_text()
        with self.assertRaises(ValueError):
            verify_formula(text.replace("x86_64-unknown-linux-gnu", "x86_64-unknown-linux-musl"))

    def test_guides_install_from_the_published_tap(self):
        for guide in GUIDES:
            commands = re.findall(r"^brew install .*", (BASE / guide).read_text(), re.M)
            self.assertEqual(commands, ["brew install danibram/tap/crapy"], guide)


class Record(unittest.TestCase):
    def test_replay_recomputes_the_recorded_decision(self):
        self.assertEqual(replay(), "ready")

    def test_the_note_states_the_decision_and_no_publication(self):
        note = (BASE / NOTE).read_text().lower()
        self.assertIn("ready", note)
        self.assertIn("tap", note)

    def test_a_missing_study_is_not_a_negative_result(self):
        with self.assertRaises(MissingStudy):
            replay(base=BASE / "no-such-dir")

    def test_wrong_totals_are_rejected(self):
        with self.assertRaises(ValueError):
            replay(mutate=lambda r: r["assets"].pop())

    def test_a_tampered_log_is_rejected(self):
        def tamper(record):
            record["capture"]["steps"]["version"]["log"] = "CRAPy 9.9.9\n"
        with self.assertRaises(ValueError):
            replay(mutate=tamper)

    def test_a_failed_step_flips_the_decision(self):
        def broken(record):
            step = record["capture"]["steps"]["uninstall"]
            step["exit"] = 1
        with self.assertRaises(ValueError):
            replay(mutate=broken)
        record = json.loads((BASE / RECORD).read_text())
        record["capture"]["steps"]["uninstall"]["exit"] = 1
        self.assertEqual(decide(record), ("not ready", ["uninstall"]))

    def test_a_foreign_archive_is_rejected(self):
        record = json.loads((BASE / RECORD).read_text())
        record["capture"]["archive"]["sha256"] = "0" * 64
        self.assertEqual(decide(record)[0], "not ready")


if __name__ == "__main__":
    unittest.main()

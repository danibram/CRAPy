# Purpose: Replay the E5 decision on near-duplicate detection from the recorded pairs and votes.
# Invariants: Standard library only; never scans or asks a model. No majority counts as a false positive.
# Verify: python3 -I tests/acceptance/cr032.py -v
"""Recompute whether renamed or edited copies are worth reporting."""

import json
import unittest
from collections import Counter
from pathlib import Path

BASE = Path(__file__).resolve().parents[2]


def study():
    return json.loads((BASE / "research/near-clones.json").read_text())


def real(pair):
    votes = pair["votes"]
    if len(votes) < 2 or votes["opus"] != votes["astra"] and "sonnet" not in votes:
        raise ValueError(f"Missing vote for {pair['id']}")
    return Counter(votes.values())["duplicate"] >= 2


def estimate(data, kind):
    """Families per project times the share of real copies in that project's sample."""
    total = 0
    for project, families in data["families"][kind].items():
        sample = [p for p in data["pairs"] if p["kind"] == kind and p["project"] == project]
        total += families * sum(map(real, sample)) / len(sample)
    return total


def false_boilerplate(data, kind):
    sample = [p for p in data["pairs"] if p["kind"] == kind and p["boilerplate"]]
    return sum(not real(p) for p in sample) / len(sample)


def decide(data, kinds):
    gain = 1 + sum(estimate(data, kind) for kind in kinds) / estimate(data, "exact")
    false = max(false_boilerplate(data, kind) for kind in kinds)
    pairs = [p for p in data["pairs"] if p["kind"] in kinds]
    unify = sum(sum(p["unify"].values()) >= 2 for p in pairs) / len(pairs)
    if false > 0.30:
        return "reject"
    return "add" if gain >= 2 and false < 0.15 and unify >= 0.5 else "defer"


class Study(unittest.TestCase):
    def setUp(self):
        self.data = study()

    def test_the_counts_are_the_published_ones(self):
        counts = {kind: sum(real(p) for p in self.data["pairs"] if p["kind"] == kind) for kind in ("exact", "renamed", "edited")}
        self.assertEqual(counts, {"exact": 39, "renamed": 19, "edited": 20})
        self.assertEqual(Counter(p["kind"] for p in self.data["pairs"]), {"exact": 40, "renamed": 40, "edited": 40})
        self.assertEqual(round(false_boilerplate(self.data, "renamed"), 2), 0.54)
        self.assertEqual(round(false_boilerplate(self.data, "edited"), 2), 0.52)

    def test_near_copies_are_rejected_alone_and_together(self):
        for kinds in (("renamed",), ("edited",), ("renamed", "edited")):
            self.assertEqual(decide(self.data, kinds), "reject", kinds)

    def test_good_votes_would_have_added_them(self):
        for pair in self.data["pairs"]:
            pair["votes"] = {"opus": "duplicate", "astra": "duplicate"}
            pair["unify"] = {"opus": True, "astra": True}
        self.assertEqual(decide(self.data, ("renamed", "edited")), "add")

    def test_a_missing_tiebreak_is_noticed(self):
        pair = next(p for p in self.data["pairs"] if p["votes"]["opus"] != p["votes"]["astra"])
        del pair["votes"]["sonnet"]
        with self.assertRaises(ValueError):
            estimate(self.data, pair["kind"])

    def test_the_note_gives_the_counts(self):
        note = (BASE / "research/near-clones.md").read_text()
        for text in ("39 of 40", "19 of 40", "20 of 40", "54%", "52%", "near-clones.json"):
            self.assertIn(text, note)
        self.assertIn("near-clones.md", (BASE / "research/README.md").read_text())


if __name__ == "__main__":
    unittest.main()

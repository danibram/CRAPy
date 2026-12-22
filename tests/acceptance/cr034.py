# Purpose: Replay the decision on the four opt-in rules from the recorded votes.
# Invariants: Standard library only; never scans or asks a model. No majority counts as noise.
# Verify: python3 -I tests/acceptance/cr034.py -v
"""Recompute which optional warnings were precise enough to keep."""

import json
import unittest
from collections import Counter
from itertools import combinations
from pathlib import Path

BASE = Path(__file__).resolve().parents[2]
KEEP, NARROW, ENOUGH, FRESH = 0.70, 0.75, 12, 10


def study():
    return json.loads((BASE / "research/rules.json").read_text())


def label(row):
    votes = row["votes"]
    if len(votes) < 2 or votes["opus"] != votes["astra"] and "sonnet" not in votes:
        raise ValueError(f"Missing vote for {row['id']}")
    name, count = Counter(votes.values()).most_common(1)[0]
    return name if count >= 2 else "noise"


def actionable(rows):
    return sum(label(row) == "actionable" for row in rows)


def narrowed(rows, conditions):
    """The best one or two frozen conditions that reach 75% with 12 warnings left, or None."""
    best = None
    for size in (1, 2):
        for names in combinations(conditions, size):
            left = [row for row in rows if not set(names) & set(row["silenced_by"])]
            good = actionable(left)
            if len(left) >= ENOUGH and good / len(left) >= NARROW and (best is None or good > best[1]):
                best = names, good, len(left)
    return best


def decide(data, rule):
    rows = [row for row in data["warnings"] if row["rule"] == rule]
    if len(rows) < ENOUGH:
        return "withdraw" if data["fresh_redundant_wrapper"] < FRESH else "label"
    if actionable(rows) / len(rows) >= KEEP or narrowed(rows, data["conditions"]):
        return "confirm"
    return "withdraw"


class Study(unittest.TestCase):
    def setUp(self):
        self.data = study()

    def rows(self, rule):
        return [row for row in self.data["warnings"] if row["rule"] == rule]

    def test_the_counts_are_the_published_ones(self):
        counts = {rule: (actionable(self.rows(rule)), len(self.rows(rule)))
                  for rule in ("swallowed_error", "stub", "unsafe_cast", "redundant_wrapper")}
        self.assertEqual(counts, {"swallowed_error": (6, 40), "stub": (10, 40), "unsafe_cast": (11, 40), "redundant_wrapper": (4, 6)})
        self.assertEqual(self.data["fresh_redundant_wrapper"], 2)
        self.assertEqual(len(self.data["fresh_projects"]), 10)

    def test_no_rule_earned_a_place_in_the_release(self):
        for rule in ("swallowed_error", "stub", "unsafe_cast", "redundant_wrapper"):
            self.assertEqual(decide(self.data, rule), "withdraw", rule)

    def test_a_precise_rule_would_have_been_kept(self):
        for row in self.rows("stub"):
            row["votes"] = {"opus": "actionable", "astra": "actionable"}
        self.assertEqual(decide(self.data, "stub"), "confirm")

    def test_a_missing_tiebreak_is_noticed(self):
        row = next(row for row in self.data["warnings"] if "sonnet" in row["votes"])
        del row["votes"]["sonnet"]
        with self.assertRaises(ValueError):
            decide(self.data, row["rule"])

    def test_the_note_gives_the_counts_and_where_the_code_is(self):
        note = (BASE / "research/rules.md").read_text()
        for text in ("6 of 40", "10 of 40", "11 of 40", "7b3e7d0", "c587242", "rules.json"):
            self.assertIn(text, note)
        self.assertIn("rules.md", (BASE / "research/README.md").read_text())


if __name__ == "__main__":
    unittest.main()

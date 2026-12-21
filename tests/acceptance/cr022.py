# Purpose: Replay the E4 decision from the scan, the draw and the 100 pairs of blind labels.
# Invariants: Uses only the standard library and repository files; never fetches, scans or asks a model.
#   A split vote stays a split: the decision must hold however a person would settle it, or it is "undecided".
#   A missing study raises MissingStudy, never a negative decision.
# Verify: python3 -I tests/acceptance/cr022.py -v
"""Recompute the E4 decision from research/e4.json."""

import copy
import hashlib
import importlib.util
import json
import unittest
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("cr022_draw", HERE / "cr022_draw.py")
DRAW = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(DRAW)
check = DRAW.check

RECORD = "research/e4.json"
NOTE = "research/e4.md"
LABELS = {"actionable", "noise", "parser_error"}
REVIEWERS = {"opus": "claude-opus-5-6", "astra": "gpt-6.3-astra"}
ACTIONABLE, NOISE, PARSED = 70, 35, 0.99


def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode()).hexdigest()


def outcome(votes):
    labels = {vote["label"] for vote in votes.values()}
    return labels.pop() if len(labels) == 1 else "split"


def table(labels, findings, key):
    out = {}
    for item in findings:
        row = out.setdefault(item[key], {"actionable": 0, "noise": 0, "parser_error": 0, "split": 0})
        row[outcome(labels[item["id"]])] += 1
    return out


def decide(counts, coverage):
    """The E4 thresholds, applied to the whole range the split votes leave open."""
    split = counts["split"]
    most, least = counts["actionable"] + split, counts["actionable"]
    below = sorted(name for name, (parsed, eligible) in coverage.items() if parsed / eligible < PARSED)
    missed = ["actionable"] if most < ACTIONABLE else []
    missed += [f"parsed:{name}" for name in below]
    if missed:
        promotion = "blocked"
    else:
        promotion = "allowed" if least >= ACTIONABLE else "undecided"
    if counts["noise"] > NOISE:
        recalibrate = "required"
    else:
        recalibrate = "undecided" if counts["noise"] + split > NOISE else "not_required"
    return {"promotion": promotion, "missed": missed, "recalibration": recalibrate, "actionable_range": [least, most]}


def replay(record, scan, sample):
    findings = sample["findings"]
    labels = record["labels"]
    check(list(labels) == [item["id"] for item in findings], "one entry per drawn finding, in draw order")
    for name, votes in labels.items():
        check(set(votes) == set(REVIEWERS), f"{name}: both reviewers vote")
        for vote in votes.values():
            check(set(vote) == {"label", "reason"} and vote["label"] in LABELS and vote["reason"].strip(), f"{name}: bad vote")
    check(record["labels_sha256"] == digest(labels), "the labels changed after they were recorded")
    check({r: v["model"] for r, v in record["reviewers"].items()} == REVIEWERS, "other reviewers")
    check(all(v["effort"] == "high" for v in record["reviewers"].values()), "another effort")
    counts = {k: 0 for k in ("actionable", "noise", "parser_error", "split")} | Counter(outcome(v) for v in labels.values())
    check(record["counts"] == counts, "wrong counts")
    for reviewer in REVIEWERS:
        mine = Counter(v[reviewer]["label"] for v in labels.values())
        check(record["reviewers"][reviewer]["counts"] == {k: mine[k] for k in sorted(LABELS)}, f"{reviewer}: wrong counts")
    check(record["by_rule"] == table(labels, findings, "rule"), "wrong counts per rule")
    check(record["by_language"] == table(labels, findings, "language"), "wrong counts per language")
    check(record["unresolved"] == [k for k, v in labels.items() if outcome(v) == "split"], "a disagreement is hidden")
    coverage = {c["name"]: c["coverage"] for c in scan["candidates"]}
    check(record["coverage"] == coverage, "coverage differs from the scan")
    decision = {name: decide(counts, value) for name, value in coverage.items()}
    check(record["decision"] == decision, "the decision does not follow from the labels")
    return decision


def load():
    return DRAW.read(RECORD), DRAW.read(DRAW.SCAN), DRAW.read(DRAW.SAMPLE)


class Decide(unittest.TestCase):
    GOOD = {"go": [100, 100], "rust": [99, 100]}

    def counts(self, actionable, noise, split):
        return {"actionable": actionable, "noise": noise, "parser_error": 100 - actionable - noise - split, "split": split}

    def test_the_thresholds_are_inclusive(self):
        got = decide(self.counts(70, 30, 0), self.GOOD)
        self.assertEqual((got["promotion"], got["recalibration"]), ("allowed", "not_required"))
        self.assertEqual(decide(self.counts(69, 31, 0), self.GOOD)["promotion"], "blocked")
        self.assertEqual(decide(self.counts(64, 36, 0), self.GOOD)["recalibration"], "required")
        self.assertEqual(decide(self.counts(65, 35, 0), self.GOOD)["recalibration"], "not_required")

    def test_open_disagreements_can_leave_the_decision_open(self):
        got = decide(self.counts(60, 25, 15), self.GOOD)
        self.assertEqual((got["promotion"], got["recalibration"]), ("undecided", "undecided"))
        self.assertEqual(got["actionable_range"], [60, 75])

    def test_one_language_below_the_target_blocks(self):
        got = decide(self.counts(90, 10, 0), {"go": [100, 100], "typescript": [305, 312]})
        self.assertEqual((got["promotion"], got["missed"]), ("blocked", ["parsed:typescript"]))


class Record(unittest.TestCase):
    def test_the_decision_replays(self):
        for got in replay(*load()).values():
            self.assertEqual(got["promotion"], "blocked")
            self.assertEqual(got["missed"], ["actionable", "parsed:typescript"])
            self.assertEqual(got["recalibration"], "required")

    def test_changed_votes_and_hidden_disagreements_are_caught(self):
        record, scan, sample = load()
        first = record["unresolved"][0]
        for change in (
            lambda r: r["labels"][first]["opus"].update(label="actionable"),
            lambda r: r["labels"][first]["opus"].update(reason="Another reason."),
            lambda r: r["unresolved"].pop(),
            lambda r: r["counts"].update(actionable=70),
            lambda r: r["labels"].pop(first),
            lambda r: r["coverage"]["v0.3"].update(typescript=[312, 312]),
            lambda r: r["decision"]["v0.3"].update(promotion="allowed"),
        ):
            bad = copy.deepcopy(record)
            change(bad)
            with self.assertRaises(ValueError):
                replay(bad, scan, sample)

    def test_the_prompt_is_recorded(self):
        record = load()[0]
        self.assertEqual(hashlib.sha256(record["prompt"].encode()).hexdigest(), record["prompt_sha256"])
        for label in LABELS:
            self.assertIn(label, record["prompt"])

    def test_nothing_local_is_recorded(self):
        text = json.dumps(load()[0])
        for word in ("/Users/", "/private/", "/var/folders", "session_id"):
            self.assertNotIn(word, text)

    def test_the_note_gives_the_counts_and_the_plan_links_it(self):
        note = (DRAW.BASE / NOTE).read_text()
        for word in ("40", "20", "60", "97.76%", "305", "312", "CR-063", "CR-064"):
            self.assertIn(word, note)
        self.assertIn("e4.md", (DRAW.BASE / "docs/plans/validation.md").read_text())
        tickets = (DRAW.BASE / "docs/plans/tickets.md").read_text()
        self.assertIn("| CR-063 · ", tickets)
        self.assertIn("| CR-064 · ", tickets)


if __name__ == "__main__":
    unittest.main()

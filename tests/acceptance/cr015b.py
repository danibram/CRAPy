# Purpose: Replay the E1b decision from the 45 pinned run records of the E1b study, with the E1 rule.
# Invariants: Uses only the standard library and repository files; never fetches, runs an agent or publishes.
#   The rule, the totals and the replay checks are those of tests/acceptance/cr015.py, imported by path.
#   A missing study raises MissingStudy, never a negative decision.
# Verify: python3 -I tests/acceptance/cr015b.py -v
"""Recompute the E1b entry-point decision from research/e1b.json."""

import copy
import importlib.util
import json
import unittest
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
BASE = HERE.parents[1]
RECORD = "research/e1b.json"
NOTE = "research/e1b.md"
SPEC = importlib.util.spec_from_file_location("cr015", HERE / "cr015.py")
E1 = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(E1)


def load(base=BASE):
    path = base / RECORD
    if not path.exists():
        raise E1.MissingStudy(f"{RECORD} is missing")
    return json.loads(path.read_text())


def replay(record):
    runs = record["runs"]
    E1.check(all(r.get("suite") == "e1b" for r in runs), "every run belongs to the E1b suite")
    E1.check(Counter(r["kind"] for r in runs) == {"debt": 18, "feature": 27}, "six debt and nine feature tasks, three runs each")
    E1.check(record.get("by_kind") == by_kind(runs), "recorded per-kind counts differ from the runs")
    return E1.replay(record)


def by_kind(runs):
    return {kind: {mode: sum(r["solved"] for r in runs if r["kind"] == kind and r["mode"] == mode) for mode in E1.MODES}
            for kind in ("debt", "feature")}


class Record(unittest.TestCase):
    def test_replay_recomputes_the_recorded_decision(self):
        self.assertIn(replay(load())["outcome"], {"selected", "inconclusive"})

    def test_the_note_states_the_outcome_the_counts_and_links_e1(self):
        record = load()
        note = (BASE / NOTE).read_text()
        self.assertIn(record["decision"]["outcome"], note)
        for mode in E1.MODES:
            self.assertIn(f"{record['totals'][mode]['solved']} of 15", note)
        self.assertIn("e1.md", note)

    def test_a_missing_study_is_not_a_negative_result(self):
        with self.assertRaises(E1.MissingStudy):
            load(BASE / "no-such-dir")

    def test_a_tampered_run_is_rejected(self):
        record = copy.deepcopy(load())
        record["runs"][0]["tokens"]["input"] += 1
        with self.assertRaises(ValueError):
            replay(record)

    def test_an_e1_run_is_rejected(self):
        record = copy.deepcopy(load())
        record["runs"][0]["suite"] = "e1"
        record["runs_sha256"] = E1.digest(record["runs"])
        with self.assertRaises(ValueError):
            replay(record)

    def test_wrong_per_kind_counts_are_rejected(self):
        record = copy.deepcopy(load())
        record["by_kind"]["debt"]["skill"] += 1
        with self.assertRaises(ValueError):
            replay(record)

    def test_a_changed_decision_is_rejected(self):
        record = copy.deepcopy(load())
        record["decision"] = {"outcome": "selected", "default": "hook"}
        with self.assertRaises(ValueError):
            replay(record)


if __name__ == "__main__":
    unittest.main()

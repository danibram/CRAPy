# Purpose: Replay the E8 decision from the recorded trials and blind votes.
# Invariants: Standard library only; never runs an agent or asks a model. A missing vote raises, it never counts as a tie.
# Verify: python3 -I tests/acceptance/cr066.py -v
"""Recompute whether CRAPy's feedback improved the code in the E8 study."""

import json
import re
import unittest
from collections import Counter
from pathlib import Path
from statistics import median

BASE = Path(__file__).resolve().parents[2]
ARMS = ("none", "sentence", "crapy", "hints")
PAIRS = (("hints", "none"), ("hints", "crapy"), ("hints", "sentence"), ("crapy", "none"))
JUDGES = ("opus", "astra")


def study():
    data = json.loads((BASE / "research/feedback.json").read_text())
    winners = {}
    for task, repeat, first, second, judge, winner, _ in data["votes"]:
        key = task, repeat, first, second, judge
        if key in winners or winner not in (first, second, "tie"):
            raise ValueError(f"Invalid or duplicate vote for {key}")
        winners[key] = winner
    return data["trials"], winners


def scores(trials, winners, a, b):
    """Points per task. A judge that changes its answer with the order counts as a tie."""
    points = Counter()
    for task, repeat in sorted({(t["task"], t["repeat"]) for t in trials}):
        points[task] += 0
        for judge in JUDGES:
            answers = {winners[task, repeat, a, b, judge], winners[task, repeat, b, a, judge]}
            if len(answers) == 1:
                points[task] += {a: 1, b: -1}.get(answers.pop(), 0)
    values = points.values()
    return sum(v > 0 for v in values), sum(v < 0 for v in values), sum(v == 0 for v in values)


def passed(trials, arm):
    return sum(t["tests_pass"] and t["hidden_pass"] for t in trials if t["arm"] == arm)


def improves(trials, winners, a, b):
    wins, losses, _ = scores(trials, winners, a, b)
    return wins >= 8 and losses <= 2 and passed(trials, a) >= passed(trials, b)


class Study(unittest.TestCase):
    def setUp(self):
        self.trials, self.winners = study()

    def test_every_arm_ran_every_task_three_times(self):
        runs = Counter((t["task"], t["arm"]) for t in self.trials)
        self.assertEqual(len(self.trials), 144)
        self.assertEqual(len({task for task, _ in runs}), 12)
        self.assertEqual({arm for _, arm in runs}, set(ARMS))
        self.assertEqual(set(runs.values()), {3})
        self.assertEqual(len(self.winners), 36 * len(PAIRS) * 2 * len(JUDGES))

    def test_the_counts_are_the_published_ones(self):
        counts = {pair: scores(self.trials, self.winners, *pair) for pair in PAIRS}
        self.assertEqual(counts, {
            ("hints", "none"): (12, 0, 0), ("hints", "crapy"): (1, 9, 2),
            ("hints", "sentence"): (4, 6, 2), ("crapy", "none"): (12, 0, 0),
        })
        self.assertEqual([passed(self.trials, arm) for arm in ARMS], [36] * 4)

    def test_crapy_improved_the_code_and_the_hints_did_not(self):
        self.assertTrue(improves(self.trials, self.winners, "crapy", "none"))
        self.assertTrue(improves(self.trials, self.winners, "hints", "none"))
        self.assertFalse(improves(self.trials, self.winners, "hints", "crapy"))
        self.assertFalse(improves(self.trials, self.winners, "hints", "sentence"))

    def test_a_changed_vote_or_a_missing_one_is_noticed(self):
        flipped = {key: "none" if set(key[2:4]) == {"crapy", "none"} else winner for key, winner in self.winners.items()}
        self.assertFalse(improves(self.trials, flipped, "crapy", "none"))
        missing = dict(self.winners)
        missing.popitem()
        with self.assertRaises(KeyError):
            [scores(self.trials, missing, *pair) for pair in PAIRS]

    def test_the_guides_quote_the_complexity_and_cost_in_the_record(self):
        left = {arm: [trial["cognitive_after"] for trial in self.trials if trial["arm"] == arm] for arm in ARMS}
        self.assertEqual({arm: (sum(value > 20 for value in values), median(values)) for arm, values in left.items()},
                         {"none": (33, 29.5), "sentence": (13, 13), "crapy": (0, 9), "hints": (0, 11)})
        self.assertEqual({min(t["cognitive_before"] for t in self.trials), max(t["cognitive_before"] for t in self.trials)}, {22, 29})
        cost = {arm: sum(t["usd"] for t in self.trials if t["arm"] == arm) / 36 for arm in ("none", "crapy")}
        self.assertEqual((f"{cost['none']:.2f}", f"{cost['crapy']:.2f}"), ("0.08", "0.10"))
        note = (BASE / "research/feedback.md").read_text()
        for row in ("| none | 33 of 36 | 29.5 |", "| sentence | 13 of 36 | 13 |", "| crapy | 0 of 36 | 9 |", "| hints | 0 of 36 | 11 |"):
            self.assertIn(row, note)
        for name, of in (("README.md", "of"), ("docs/es.md", "de")):
            text = (BASE / name).read_text()
            for number in (f"33 {of} 36", f"0 {of} 36", f"12 {of} 12", f"13 {of} 36"):
                self.assertIn(number, text, name)

    def test_the_landing_page_draws_the_recorded_runs(self):
        script = (BASE / "site/main.js").read_text()
        for name, arm in (("a", "none"), ("b", "crapy")):
            drawn = [int(value) for value in re.search(rf"\b{name}=\[([\d,]+)\]", script)[1].split(",")]
            recorded = sorted((t["task"], t["repeat"], t["cognitive_after"]) for t in self.trials if t["arm"] == arm)
            self.assertEqual(drawn, [value for *_, value in recorded])
        page = (BASE / "site/index.html").read_text()
        for number in ("0 of 36", "12 of 12", "33 did", "13 of 36", "$0.08 to $0.10"):
            self.assertIn(number, page)
        self.assertNotRegex(page, r'(?:src|href)="https?://[^"]*\.(?:css|js|woff2?)"')

    def test_the_note_reports_the_losses_and_the_limits(self):
        note = (BASE / "research/feedback.md").read_text()
        for text in ("12 of 12", "1 of 12", "9 of 12", "claude-sonnet-5-6", "sentence", "144", "feedback.json"):
            self.assertIn(text, note)
        self.assertIn("feedback.md", (BASE / "research/README.md").read_text())


if __name__ == "__main__":
    unittest.main()

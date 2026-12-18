import json
import random
import unittest

import numpy as np
from corpus import METRICS
from review import OBSERVATIONS
from review_pairs import paired_results, sample_project
from review_signals import MEASUREMENTS, RESULT, extensions, folds, matched, study
from scales_v3 import EXTRA


class SignalTests(unittest.TestCase):
    def test_test_reviewers_never_enter_training(self):
        projects = np.array(["a", "a", "b", "c"])
        reviewers = np.array([3, 5, 3, 1])
        seen = np.zeros(4, dtype=int)
        for train, test in folds(projects, reviewers):
            seen[test] += 1
            self.assertFalse(set(projects[train]) & set(projects[test]))
            self.assertFalse(set(reviewers[train]) & set(reviewers[test]))
            self.assertTrue(train[-1] or test[-1])
        self.assertEqual(list(seen), [1] * 4)

    def test_macro_concordance_gives_each_mixed_group_equal_weight(self):
        keys = ["a", "a", "a", "b", "b", "c"]
        y = np.array([True, False, False, True, False, False])
        scores = {"risk": np.array([2, 0, 1, 1, 1, 99])}
        result = matched(keys, y, scores)
        self.assertEqual(result["pairs"], 3)
        self.assertEqual(result["functions_in_mixed_groups"], 5)
        self.assertEqual(result["macro_concordance"], {"risk": 0.75})
        self.assertIsNone(matched(range(6), y, scores)["macro_concordance"])

    def test_extra_trigger_keeps_existing_flags_and_respects_boundary(self):
        base = np.array([True, False, False])
        extra = {k: np.array([0, 4, 5]) for k in EXTRA}
        options = extensions(base, extra, dict.fromkeys(EXTRA, 8))
        for flag in options.values():
            self.assertTrue(flag[0])
        self.assertEqual(list(options["local_dependency_edges>4"]), [True, False, True])

    def test_frozen_measurements_and_alignment(self):
        data = json.loads(OBSERVATIONS.read_text())
        extra = json.loads(MEASUREMENTS.read_text())
        report = study(data, extra)
        self.assertEqual(report, json.loads(RESULT.read_text()))
        for result in report["languages"].values():
            self.assertEqual(
                sum(result["one_extra_trigger"]["fold_choices"].values()),
                result["within_project"]["groups"],
            )
        extra["rows"].reverse()
        with self.assertRaises(ValueError):
            study(data, extra)


class PairTests(unittest.TestCase):
    def test_only_new_flags_receive_distinct_controls_of_similar_size(self):
        def case(lines, metric):
            return {"counts": [1, 0, 0, lines, 0, 0, 0], "simple_statements": metric}

        pool = [case(18, 15), case(18, 17), case(18, 14), case(21, 8), case(80, 16)]
        sample, counts = sample_project(
            pool, dict.fromkeys(METRICS, 60), "simple_statements", 14, random.Random(1)
        )
        self.assertEqual(
            counts,
            {
                "functions": 5,
                "default_flags": 1,
                "additional_flags": 2,
                "sampled_pairs": 1,
            },
        )
        self.assertEqual([c["flag"] for c in sample], [True, False])
        self.assertEqual(sample[1]["simple_statements"], 14)

    def test_pairs_require_consensus_on_both_sides_in_same_project(self):
        key = {
            "cases": {
                name: {"project": p, "language": "python", "pair": 0, "flag": flag}
                for p in ("a", "b")
                for name, flag in ((p + "1", True), (p + "2", False))
            }
        }
        votes = [
            {"item": "a1", "assessment": "review"},
            {"item": "b2", "assessment": "continue"},
        ]
        self.assertEqual(paired_results(key, votes)["python"], {"incomplete": 2})
        votes.extend(
            [
                {"item": "a2", "assessment": "continue"},
                {"item": "b1", "assessment": "continue"},
            ]
        )
        self.assertEqual(
            paired_results(key, votes)["python"],
            {"flagged_only_review": 1, "both_continue": 1},
        )
        del key["cases"]["a1"]
        with self.assertRaises(ValueError):
            paired_results(key, votes)

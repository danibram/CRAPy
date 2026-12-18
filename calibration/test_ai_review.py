import json
import unittest

import numpy as np
from ai_length import CHECKS, historical
from ai_length import OUTPUT as LENGTH_OUTPUT
from ai_length import VOTES as LENGTH_VOTES
from ai_review import (
    OUTPUT,
    REVIEWERS,
    VOTES,
    choose_factor,
    comparison,
    panel,
    predict,
)
from ballot import consensus
from confirmation import added
from corpus import METRICS, sha
from review import OBSERVATIONS, rules


def form(reviewer, decision):
    return {
        "study": "test",
        "reviewer": reviewer,
        "reviewer_type": "ai",
        "batch": "javascript-01",
        "votes": [
            {
                "id": "sample",
                "decision": decision,
                "reason": "flow" if decision == "review" else "",
            }
        ],
    }


class AgentTests(unittest.TestCase):
    def setUp(self):
        self.key = {"study": "test", "cases": {"sample": {"language": "javascript"}}}
        self.forms = [form(r, "review") for r in REVIEWERS]

    def test_ai_cannot_enter_the_human_study_or_vice_versa(self):
        with self.assertRaisesRegex(ValueError, "human"):
            consensus(self.key, self.forms)
        del self.forms[0]["reviewer_type"]
        with self.assertRaisesRegex(ValueError, "ai"):
            panel(self.key, self.forms)

    def test_partial_duplicate_unexpected_or_wrong_batch_fails(self):
        for forms in (
            self.forms[:2],
            self.forms + self.forms[:1],
            self.forms[:2] + [form("another", "review")],
            self.forms[:2] + [{**self.forms[2], "batch": "python-01"}],
        ):
            with self.assertRaises(ValueError):
                panel(self.key, forms)

    def test_majority_does_not_replace_strict_consensus(self):
        self.forms[0] = form(REVIEWERS[0], "continue")
        _, _, strict, majority = panel(self.key, self.forms)
        self.assertEqual(strict, [])
        self.assertEqual(majority[0]["assessment"], "review")
        self.forms[1] = form(REVIEWERS[1], "unsure")
        self.assertEqual(panel(self.key, self.forms)[3], [])
        self.forms[0] = form(REVIEWERS[0], "review")
        _, _, strict, majority = panel(self.key, self.forms)
        self.assertEqual(strict, majority)
        self.assertEqual(len(strict), 1)

    def test_frozen_vote_ledgers_do_not_overlap(self):
        keys = set()
        for source, output, total in [
            (VOTES, OUTPUT, 291),
            (LENGTH_VOTES, LENGTH_OUTPUT, 120),
        ]:
            data = json.loads(output.read_text())
            self.assertEqual(data["inputs"][source.name], sha(source))
            self.assertEqual(data["human_votes"], 0)
            forms = [json.loads(line) for line in source.read_text().splitlines()]
            self.assertEqual(len(forms), data["forms"])
            agents = {}
            for ballot in forms:
                self.assertEqual(ballot["reviewer_type"], "ai")
                self.assertEqual(ballot["study"], data["study"])
                for vote in ballot["votes"]:
                    item = vote["id"]
                    self.assertNotIn(item, keys)
                    voters = agents.setdefault(item, set())
                    self.assertNotIn(ballot["reviewer"], voters)
                    voters.add(ballot["reviewer"])
            self.assertEqual(len(agents), total)
            self.assertTrue(all(len(voters) == 3 for voters in agents.values()))
            keys.update(agents)


class CalibrationTests(unittest.TestCase):
    def test_predictions_exclude_the_entire_test_project(self):
        projects = np.array(["a", "a", "b", "b", "c", "c"])
        flags = np.array([[True, False], [False, True]] * 3)
        y = np.array([False, True, True, False, True, False])
        w = np.array([10, 10, 1, 1, 1, 1])
        predicted, choices = predict(projects, flags, y, w)
        self.assertEqual(choices, {"a": 1, "b": 1.25, "c": 1.25})
        self.assertEqual(predicted.tolist(), (~y).tolist())
        self.assertEqual(choose_factor(flags[:4], y[:4], np.ones(4)), 0)
        self.assertIsNone(predict(projects, flags, projects == "a", w)[0])

    def test_absent_sampling_group_blocks_estimation(self):
        cases = {"a": {"project": "p", "band": 5, "additional": False}}
        report = comparison(cases, [], "python", {}, tune=True)
        self.assertEqual(report["status"], "insufficient_consensus")
        self.assertNotIn("scaled", report)

    def test_length_rule_keeps_equality_and_does_not_double_count_flags(self):
        data = json.loads(OBSERVATIONS.read_text())
        limits = rules(data["header"]["policy"])[0]
        report = json.loads(LENGTH_OUTPUT.read_text())
        for lang in CHECKS:
            for lines, complexity, expected in [
                (40, 1, False),
                (41, 1, True),
                (41, 15, False),
            ]:
                counts = [0] * len(METRICS)
                counts[METRICS.index("code_lines")] = lines
                counts[METRICS.index("cyclomatic")] = complexity
                case = {"language": lang, "counts": counts, "code_lines": lines}
                self.assertEqual(added(case, limits, CHECKS), expected)
            self.assertEqual(
                historical(data, lang), report["languages"][lang]["archived_pr_proxy"]
            )

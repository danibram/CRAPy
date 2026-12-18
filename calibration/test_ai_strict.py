import json
import unittest
from collections import Counter

from ai_strict import (
    LANGUAGES,
    METRICS,
    OBSERVATIONS,
    OUTPUT,
    PROTOCOL,
    ROLES,
    VOTES,
    assess,
    choose,
    sources,
)
from confirmation import meets
from corpus import sha


class StrictReviewTests(unittest.TestCase):
    def setUp(self):
        self.policy = json.loads(OBSERVATIONS.read_text())["header"]["policy"]
        self.key = {"study": "blind", "cases": {}}
        for project in ("one", "two", "three"):
            for lines in (5, 65):
                counts = [0] * len(METRICS)
                counts[METRICS.index("code_lines")] = lines
                self.key["cases"][f"{project}-{lines}"] = {
                    "language": "go",
                    "project": project,
                    "counts": counts,
                    "code_lines": lines,
                    "band": 5 if lines == 5 else 110,
                    "share": 1.0,
                    "additional": False,
                }
        self.forms = [
            {
                "reviewer": f"ai-go-{role}",
                "reviewer_type": "ai",
                "study": "blind",
                "batch": "go-01",
                "votes": [
                    {
                        "id": item,
                        "decision": "review" if item.endswith("-65") else "continue",
                        "reason": "size" if item.endswith("-65") else "",
                    }
                    for item in self.key["cases"]
                ],
            }
            for role in ROLES
        ]

    def test_a_majority_cannot_fill_a_missing_group(self):
        self.forms[2]["votes"][1].update(decision="continue", reason="")
        report = assess(self.key, self.forms, self.policy, "go")
        self.assertEqual(report["tasks"], {"agreed": 5, "split": 1})
        self.assertEqual(report["strict"]["status"], "insufficient_consensus")
        self.assertIsNone(report["selected"])
        self.forms[2]["votes"][1].update(decision="unsure")
        self.assertEqual(
            assess(self.key, self.forms, self.policy, "go")["selected"], "default"
        )

    def test_no_missing_form_human_vote_or_wrong_language(self):
        for forms in (
            self.forms[:2],
            self.forms + self.forms[:1],
            self.forms[:2] + [{**self.forms[2], "reviewer_type": "human"}],
            self.forms[:2] + [{**self.forms[2], "reviewer": "ai-rust-c"}],
        ):
            with self.assertRaises(ValueError):
                assess(self.key, forms, self.policy, "go")

    def test_keep_passing_default_and_reject_unproven_replacement(self):
        candidate = {
            "status": "candidate_meets_targets",
            "default_meets_targets": False,
        }
        self.assertEqual(choose(candidate), "candidate")
        self.assertEqual(
            choose({**candidate, "default_meets_targets": True}), "default"
        )
        self.assertIsNone(choose({"status": "below_target"}))

    def test_captured_panel_is_complete_and_matches_the_protocol(self):
        protocol = json.loads(PROTOCOL.read_text())
        result = json.loads(OUTPUT.read_text())
        self.assertEqual(len(sources()), 30)
        self.assertEqual(result["inputs"], {p.name: sha(p) for p in (PROTOCOL, VOTES)})
        self.assertEqual(result["study"], protocol["study"])
        self.assertEqual(result["human_votes"], 0)
        self.assertEqual(result["submissions"], 1800)
        self.assertTrue(result["passes"])
        by_agent = Counter()
        tasks = Counter()
        for line in VOTES.read_text().splitlines():
            form = json.loads(line)
            self.assertEqual(form["reviewer_type"], "ai")
            self.assertEqual(form["study"], protocol["study"])
            by_agent[form["reviewer"]] += len(form["votes"])
            tasks.update(vote["id"] for vote in form["votes"])
        self.assertEqual(len(by_agent), 15)
        self.assertEqual(set(by_agent.values()), {120})
        self.assertEqual(len(tasks), 600)
        self.assertEqual(set(tasks.values()), {3})
        for lang in LANGUAGES:
            r = result["languages"][lang]
            self.assertEqual(sum(r["tasks"].values()), 120)
            self.assertEqual(r["strict"]["resolved"], r["tasks"]["agreed"])
            self.assertEqual(r["strict"]["missing_groups"], 0)
            self.assertTrue(meets(r["strict"][r["selected"]]))
            self.assertTrue(result["coverage"][lang]["passes"])

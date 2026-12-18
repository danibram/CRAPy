import json
import random
import unittest

import warning_followup as follow
import warning_study as study
import warning_typescript as ts
from corpus import METRICS, sha
from review import OBSERVATIONS


def case(project, decision, length=42, complexity=4):
    return {
        "project": project,
        "assessment": decision,
        "counts": [complexity, 3, 1, length, 1, 1, 0],
    }


class WarningStudyTests(unittest.TestCase):
    def test_warning_requires_a_passing_function_and_strict_length_excess(self):
        policy = json.loads(OBSERVATIONS.read_text())["header"]["policy"]
        counts = [policy[m] for m in METRICS]
        self.assertTrue(study.is_warning(counts, policy))
        for i in range(len(counts)):
            changed = counts.copy()
            changed[i] += 1
            self.assertFalse(study.is_warning(changed, policy))
        counts[3] = 40
        self.assertFalse(study.is_warning(counts, policy))
        self.assertFalse(study.retain(counts, ["code_lines", 40]))
        self.assertTrue(study.retain(counts, ["cyclomatic", counts[0]]))

    def test_selection_rejects_lost_requests_even_when_all_noise_disappears(self):
        rows = [case(str(i), "review", 42 if i < 2 else 50) for i in range(5)]
        rows += [case(p, "continue", 42, 1) for p in "ab"]
        result = study.fit(rows)
        self.assertEqual(result["rule"], ["cyclomatic", 3])
        self.assertEqual(result["candidate"], {"useful": 5, "false_positives": 0})
        ratio = study.evaluate(rows, ["code_lines", 42])
        self.assertEqual(ratio["status"], "lost_requests")
        self.assertEqual(ratio["final"], ratio["baseline"])
        rows[0]["counts"][3] = 43
        self.assertEqual(study.evaluate(rows, ["code_lines", 42])["status"], "adopt")
        rows[-1]["project"] = "a"
        self.assertEqual(
            study.evaluate(rows, ["code_lines", 42])["status"], "insufficient_projects"
        )
        self.assertIsNone(study.fit(rows[:5])["rule"])

    def test_panel_requires_all_three_reviewers_and_rejects_majority(self):
        key = {"study": "example", "cases": {str(i): {} for i in range(5)}}
        forms = []
        for role in study.reviewers("train"):
            ids = list(key["cases"])
            random.Random(role).shuffle(ids)
            forms.append(
                {
                    "study": "example",
                    "reviewer_type": "ai",
                    "reviewer": "ai-" + role,
                    "batch": 1,
                    "votes": [
                        {"id": i, "decision": "continue", "reason": ""} for i in ids
                    ],
                }
            )
        forms[-1]["votes"][0].update(decision="review", reason="size")
        summary, cases = study.verify_panel(key, "train", forms)
        self.assertEqual(len(cases), 4)
        self.assertEqual(summary["tasks"]["split"], 1)
        for invalid in [
            forms[:2],
            forms + forms[:1],
            forms[:2] + [{**forms[-1], "reviewer_type": "human"}],
        ]:
            with self.assertRaises(ValueError):
                study.verify_panel(key, "train", invalid)

    def test_archive_has_disjoint_panels_and_validated_profile(self):
        self.assertEqual(len(study.sources() + follow.sources() + ts.sources()), 46)
        ids = set()
        aliases = set()
        for split, protocol in (
            ("train", study.PROTOCOL),
            ("test", study.PROTOCOL),
            (follow.NAME, follow.PROTOCOL),
            (ts.NAME, ts.PROTOCOL),
        ):
            sample = json.loads(protocol.read_text())["samples"][split]
            votes = [
                json.loads(line) for line in study.VOTES[split].read_text().splitlines()
            ]
            self.assertEqual(len(votes) * 5, sample["tasks"] * 3)
            self.assertEqual({f["reviewer_type"] for f in votes}, {"ai"})
            self.assertEqual({f["study"] for f in votes}, {sample["study"]})
            reviewers = {f["reviewer"] for f in votes}
            self.assertEqual(len(reviewers), 3)
            self.assertFalse(aliases & reviewers)
            aliases.update(reviewers)
            tasks = {v["id"] for f in votes for v in f["votes"]}
            self.assertEqual(len(tasks), sample["tasks"])
            self.assertFalse(ids & tasks)
            ids.update(tasks)
        self.assertEqual(len(ids), 420)
        result = json.loads(ts.OUTPUT.read_text())
        self.assertEqual(len(result["workload"]), 46)
        self.assertEqual(result["profile_sha256"], sha(ts.PROFILE))
        self.assertEqual(study.profile(result["languages"]), ts.PROFILE.read_text())
        for lang, item in result["languages"].items():
            if item["selected"] is None:
                self.assertEqual(item["baseline"], item["final"], lang)
            else:
                self.assertTrue(
                    study.keeps_requests(item["baseline"], item["final"]), lang
                )
                self.assertLess(
                    item["final"]["false_positives"],
                    item["baseline"]["false_positives"],
                    lang,
                )

    def test_replication_excludes_spec_paths_and_keeps_original_rule(self):
        for path in ["transforms_spec.ts", "src/specs/service.ts", "src/test-a.tsx"]:
            self.assertRegex(path, ts.TEST)
        self.assertNotRegex("src/special/contest.ts", ts.TEST)
        previous = json.loads(follow.OUTPUT.read_text())["languages"]
        report = json.loads(ts.OUTPUT.read_text())["languages"]
        self.assertEqual(
            report["typescript"]["rule"], previous["typescript"]["selected"]
        )
        for lang in set(report) - {"typescript"}:
            self.assertEqual(report[lang], previous[lang])

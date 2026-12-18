import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

import numpy as np
from ballot import consensus, evaluate_ballots, render, snippet, task_id
from corpus import METRICS
from language_profiles import LANGUAGES
from review import OBSERVATIONS, RESULT, choose, evaluate, rules, single_changes, study
from review_data import anchor, enclosing, select, source_url
from review_overlap import REPORT as OVERLAP
from review_overlap import assess


class ArchiveOverlapTests(unittest.TestCase):
    def test_only_same_excerpt_and_distinct_accounts_count(self):
        case = {"language": "go", "body": "same"}
        item = task_id(case, snippet("before\r\ncode\r\nafter", 2, 2))
        self.assertEqual(item, task_id(case, "code"))
        row = {
            "item": item,
            "pr": 1,
            "path": "a.go",
            "reviewer": "one",
            "assessment": "approval",
        }
        other = {**row, "reviewer": "two"}
        samples = {"panel": {item}}
        rows = [row, row, {**other, "item": task_id(case, "changed")}]
        result = assess(rows, samples)
        self.assertEqual(result["matching_tasks"]["panel"], 1)
        self.assertEqual(result["any_pr"]["multiple_accounts"], 0)
        rows.append({**other, "pr": 2, "assessment": "omit"})
        result = assess(rows, samples)
        self.assertEqual(result["any_pr"]["multiple_accounts"], 1)
        self.assertEqual(result["same_pr_and_path"]["multiple_accounts"], 0)
        self.assertEqual(result["eligible_any_pr"]["multiple_accounts"], 0)
        result = assess([row, other], samples)
        self.assertEqual(result["eligible_any_pr"]["multiple_accounts"], 1)

    def test_archive_accounts_for_every_candidate_before_selection(self):
        report = json.loads(OVERLAP.read_text())
        self.assertEqual(set(report["languages"]), set(LANGUAGES))
        self.assertEqual(
            sum(row["aligned_comments"] for row in report["languages"].values())
            + sum(report["excluded"].values()),
            report["candidates"],
        )


class AlignmentTests(unittest.TestCase):
    def test_exact_new_side_and_changed_line(self):
        diff = "@@ -2,3 +2,4 @@ def f():\n context\n-old\n+one\n+two"
        source = "intro\r\ncontext\r\none\r\ntwo\r\nrest"
        self.assertEqual(anchor(diff, source), 4)
        self.assertIsNone(anchor(diff, source.replace("one", "x")))
        self.assertIsNone(anchor(diff.replace("+2,4", "+1,4"), source))
        self.assertIsNone(anchor(diff + "\n rest", source))
        self.assertIsNone(anchor(diff + "\n-removed", source))

    def test_single_innermost_range(self):
        rows = [[1, 10], [3, 4]]
        self.assertEqual(enclosing(rows, 4), [3, 4])
        self.assertIsNone(enclosing(rows + [[3, 4]], 3))
        self.assertIsNone(enclosing(rows, 11))

    def test_source_has_fixed_host_and_revision(self):
        row = {"repo": "a/b", "sha": "f" * 40, "path": "a #.ts"}
        self.assertTrue(source_url(row).endswith("/a%20%23.ts"))
        for bad in [{"repo": "a/../b"}, {"sha": "main"}, {"path": "../other.rs"}]:
            with self.assertRaises(ValueError):
                source_url({**row, **bad})

    def test_repeated_bodies_and_pr_revisions_do_not_add_votes(self):
        original = {
            "language": "go",
            "pr": 1,
            "body": "x",
            "submitted_at": "2025-01",
            "comment": 1,
        }
        later = {**original, "submitted_at": "2025-02", "body": "later"}
        other = {**original, "pr": 2, "comment": 2}
        cases, dropped = select([later, other, original])
        self.assertEqual(cases, [original])
        self.assertEqual(dropped, {"duplicate_body": 1, "additional_pr_anchor": 1})


class DecisionTests(unittest.TestCase):
    def setUp(self):
        self.data = json.loads(OBSERVATIONS.read_text())
        self.policy = self.data["header"]["policy"]

    def test_each_repository_is_held_out_whole(self):
        cases = [
            {"project": p, "counts": [1, 0, 0, n, 0, 0, 0], "assessment": label}
            for p in ("a", "b", "c")
            for n, label in ((5, "continue"), (90, "review"))
        ]
        with patch("review.choose", wraps=choose) as fit:
            result = evaluate(cases, self.policy)
        self.assertEqual(result["default"]["balanced_accuracy"], 1)
        self.assertEqual([len(c.args[1]) for c in fit.call_args_list], [4] * 9 + [6, 6])
        self.assertEqual(result["fold_factors"], {"1": 3})
        self.assertEqual(result["delta_balanced_accuracy_95"], [0, 0])

    def test_no_guess_on_one_project_or_missing_outcome(self):
        for cases in ([], [{"project": "a", "assessment": "approval"}]):
            self.assertEqual(
                evaluate(cases, self.policy)["status"], "insufficient_projects"
            )
        with self.assertRaises(ValueError):
            evaluate([{"project": "a", "assessment": "unsure"}], self.policy)

    def test_limit_is_inclusive_and_duplication_limit_stays_zero(self):
        grid = rules(self.policy)
        self.assertEqual(list(grid[0]), [self.policy[k] for k in METRICS])
        self.assertTrue((grid[:, -1] == 0).all())
        options = single_changes(grid)
        self.assertTrue((np.count_nonzero(options != grid[0], axis=1) <= 1).all())
        y = np.array([True, False, False])
        flags = np.array([[True, False], [True, False], [False, False]])
        self.assertEqual(choose(flags, y), 0)

    def test_frozen_sample_and_offline_results(self):
        result = json.loads(RESULT.read_text())
        self.assertEqual(json.loads(json.dumps(study(self.data))), result)
        self.assertEqual(len(self.data["cases"]), 720)
        self.assertEqual(set(result["languages"]), set(LANGUAGES))
        for d in result["languages"].values():
            self.assertEqual(d["status"], "exploratory")
            self.assertEqual(d["projects"], sum(d["fold_factors"].values()))
            for method in ("default", "fitted_lines", "scaled_policy", "one_limit"):
                values = d[method]
                self.assertEqual(
                    values["passed_approvals"] + values["flagged_approvals"],
                    d["assessments"]["approval"],
                )
        self.data["cases"][0]["pr"] = self.data["cases"][1]["pr"]
        with self.assertRaises(ValueError):
            study(self.data)


class BallotTests(unittest.TestCase):
    def setUp(self):
        self.key = {"study": "s", "cases": {"task": {"project": "repo"}}}

    def vote(self, reviewer, decision):
        return {
            "study": "s",
            "reviewer": reviewer,
            "votes": [
                {
                    "id": "task",
                    "decision": decision,
                    "reason": "flow" if decision == "review" else "",
                }
            ],
        }

    def test_abstention_and_disagreement_are_not_approvals(self):
        yes = self.vote("one", "review")
        unsure = self.vote("two", "unsure")
        summary, cases = consensus(self.key, [yes, unsure])
        self.assertEqual(summary["tasks"], {"insufficient": 1})
        self.assertEqual(cases, [])
        summary, cases = consensus(self.key, [yes, self.vote("two", "continue")])
        self.assertEqual(summary["tasks"], {"split": 1})
        self.assertEqual(cases, [])
        summary, cases = consensus(
            self.key, [yes, unsure, self.vote("three", "review")]
        )
        self.assertEqual(cases[0]["assessment"], "review")
        self.assertEqual(summary["reasons"], {"flow": 2})

    def test_repeated_alias_wrong_study_and_missing_reason_fail(self):
        vote = self.vote("one", "review")
        for invalid in [[vote, vote], [{**vote, "study": "another"}]]:
            with self.assertRaises(ValueError):
                consensus(self.key, invalid)
        vote["votes"][0]["reason"] = ""
        with self.assertRaises(ValueError):
            consensus(self.key, [vote])

    def test_import_keeps_direct_decisions_separate_from_archived_approvals(self):
        sample = [
            {
                "language": lang,
                "project": "repo",
                "origin": "aidev",
                "assessment": "approval",
                "source": "example",
                "body": "digest",
            }
            for lang in LANGUAGES
        ]
        _, key = render(sample)
        with TemporaryDirectory() as directory:
            path = Path(directory) / "key.json"
            path.write_text(json.dumps(key))
            files = []
            for alias in ("one", "two"):
                ballot = self.vote(alias, "review")
                ballot["study"] = key["study"]
                ballot["votes"] = [
                    {**ballot["votes"][0], "id": item} for item in key["cases"]
                ]
                files.append(path.with_name(alias + ".json"))
                files[-1].write_text(json.dumps(ballot))
            with patch("ballot.KEY", path):
                result = evaluate_ballots(files)
        self.assertEqual(result["archive_agreement"], {"different": len(LANGUAGES)})
        for lang in LANGUAGES:
            report = result["languages"][lang]
            self.assertEqual(report["assessments"], {"review": 1})
            self.assertEqual(report["status"], "insufficient_projects")

    def test_untrusted_code_is_text_and_predictions_stay_out_of_packet(self):
        source = "</script><script>window.injected=true</script>"
        html, key = render(
            [
                {
                    "language": "javascript",
                    "source": source,
                    "body": "digest",
                    "assessment": "private-label",
                    "project": "private-repo",
                }
            ]
        )
        self.assertNotIn(source, html)
        self.assertNotIn("private-label", html)
        self.assertNotIn("private-repo", html)
        self.assertEqual(len(key["cases"]), 1)

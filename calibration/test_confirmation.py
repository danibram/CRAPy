import json
import random
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile

import numpy as np
from ballot import packet_contents
from confirmation import (
    BANDS,
    LANGUAGES,
    OBSERVATIONS,
    REPORT,
    evaluate,
    fixed_comparison,
    meets,
    projects,
    rules,
    sample_project,
    weighted_summary,
    weights,
    write_batches,
)
from parser_quality import OUTPUT, coverage
from review_models import fit


class ModelTests(unittest.TestCase):
    def test_increasing_complexity_cannot_reduce_the_fitted_score(self):
        x = np.array([[0, 3], [0, 4], [3, 0], [4, 0]])
        y = np.array([False, False, True, True])
        bias, positive, negative = fit(x, y)
        self.assertLess(bias, 0)
        self.assertGreater(positive, 0)
        self.assertEqual(negative, 0)
        with self.assertRaises(ValueError):
            fit(x, np.ones_like(y))


class ParserCoverage(unittest.TestCase):
    def test_inclusive_per_language_gate_counts_failures(self):
        for parsed, expected in [(99, True), (98, False)]:
            report = coverage(
                {"sample": {"eligible": 100, "parsed": parsed, "errors": []}}
            )
            self.assertEqual(report["passes"], expected)
        report = json.loads(OUTPUT.read_text())
        for group, n in [("languages", 3), ("confirmation", 6)]:
            self.assertEqual(set(report[group]), set(LANGUAGES))
            for lang in report[group].values():
                self.assertEqual(len(lang["projects"]), n)
                self.assertEqual(coverage(lang["projects"]), lang)
                self.assertTrue(lang["passes"])
                for p in lang["projects"].values():
                    self.assertEqual(p["parsed"] + len(p["errors"]), p["eligible"])


class ConfirmationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        data = json.loads(OBSERVATIONS.read_text())
        cls.policy = data["header"]["policy"]
        cls.archive = data["cases"]

    @staticmethod
    def case(project, decision, extra=False, long=False):
        return {
            "language": "python",
            "project": project,
            "assessment": decision,
            "counts": [1, 0, 0, 65 if long else 20, 0, 0, 0],
            "band": 110 if long else 40,
            "simple_statements": 15 if extra else 14,
            "additional": extra,
            "share": 0.2 if extra else 0.8,
        }

    def test_project_and_source_separation(self):
        specs = projects(self.archive)
        report = json.loads(REPORT.read_text())
        self.assertEqual(len(specs), 30)
        self.assertEqual(set(report["cases"]), set(LANGUAGES))
        with self.assertRaises(ValueError):
            projects([{"project": specs[0]["project"].lower()}])

    def test_length_bands_restore_population_share_after_oversampling(self):
        pool = []
        for top in BANDS:
            for i in range(10):
                case = self.case("x", "review", extra=i == 0)
                case["counts"][3] = top
                pool.append(case)
        selected = sample_project(pool, random.Random(1), rules(self.policy)[0])
        self.assertEqual(len(selected), 11)
        weight = weights(selected)
        self.assertAlmostEqual(weight.sum(), 4)
        self.assertAlmostEqual(
            sum(w for c, w in zip(selected, weight, strict=True) if c["additional"]),
            0.3,
        )
        self.assertTrue(all(not c["additional"] for c in selected if c["band"] == 110))

    def test_thresholds_use_weighted_rates_and_keep_raw_counts(self):
        y = np.array([True, True, False])
        f = np.array([True, False, False])
        report = weighted_summary(y, f, np.array([0.6, 0.4, 1.0]))
        self.assertEqual(report["raw"]["sensitivity"], 0.5)
        self.assertTrue(meets(report))
        self.assertFalse(meets({**report, "specificity": 0.59}))
        self.assertFalse(meets({**report, "balanced_accuracy": 0.64999}))

    def test_comparison_excludes_each_project_and_requires_improvement(self):
        cases = [
            c
            for p in "abcdef"
            for c in (self.case(p, "review", True), self.case(p, "continue"))
        ]
        report = fixed_comparison(cases, "python", self.policy)
        self.assertEqual(report["status"], "candidate_meets_targets")
        self.assertEqual(len(report["delta_without_each_project"]), 6)
        for c in cases:
            c["simple_statements"] = 14
        self.assertEqual(
            fixed_comparison(cases, "python", self.policy)["status"], "below_target"
        )
        self.assertEqual(
            fixed_comparison(cases[:2], "python", self.policy)["status"],
            "insufficient_projects",
        )

    def test_partial_and_split_ballots_cannot_pass(self):
        key = {"study": "sample", "cases": {"task": self.case("p", "review")}}
        one = {
            "study": "sample",
            "reviewer": "one",
            "votes": [{"id": "task", "decision": "continue", "reason": ""}],
        }
        two = {
            "study": "sample",
            "reviewer": "two",
            "votes": [{"id": "task", "decision": "review", "reason": "flow"}],
        }
        for inputs, status in [
            ([], "awaiting_votes"),
            ([one], "awaiting_votes"),
            ([one, two], "insufficient_consensus"),
        ]:
            result = evaluate(key, inputs, self.policy)
            self.assertEqual(result["languages"]["python"]["status"], status)
            self.assertEqual(
                sum(result["missing_votes_by_batch"].values()), 2 - len(inputs)
            )

    def test_blind_batches_keep_original_ids_and_accept_partial_exports(self):
        sample = [
            {
                **self.case("private-project", "review"),
                "language": lang,
                "body": str(n),
                "source": f"</script> {n}",
            }
            for n in range(11)
            for lang in LANGUAGES
        ]
        tasks, key = packet_contents(sample)
        seen = []
        with TemporaryDirectory() as directory:
            path = Path(directory) / "batches.zip"
            write_batches(path, tasks, key)
            with ZipFile(path) as archive:
                self.assertEqual(len(archive.namelist()), 10)
                for name in archive.namelist():
                    html = archive.read(name).decode()
                    self.assertNotIn("private-project", html)
                    self.assertNotIn("</script> 0", html)
                    data, _ = json.JSONDecoder().raw_decode(
                        html.split("const packet = ")[1]
                    )
                    self.assertEqual(data["study"], key["study"])
                    self.assertEqual(name, data["batch"] + ".html")
                    self.assertLessEqual(len(data["tasks"]), 10)
                    for task in data["tasks"]:
                        self.assertEqual(task["language"], name.split("-")[0])
                        self.assertEqual(set(task), {"language", "id", "source"})
                    seen.extend(data["tasks"])
        self.assertCountEqual(seen, tasks)
        vote = {"id": seen[0]["id"], "decision": "continue", "reason": ""}
        ballot = {"reviewer": "one", "study": key["study"], "votes": [vote]}
        result = evaluate(key, [ballot], self.policy)
        self.assertEqual(result["missing_votes_by_batch"]["javascript-01"], 19)
        with self.assertRaises(ValueError):
            evaluate(key, [ballot, ballot], self.policy)

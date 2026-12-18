import json
import unittest
from unittest.mock import Mock

from confirmation import added
from corpus import METRICS
from review import OBSERVATIONS, rules
from review_cli import check_functions
from review_requests import REPORT, STRUCTURAL, locate, summary


class ArchivedRequestTests(unittest.TestCase):
    def setUp(self):
        self.code = "function f() {\n  run()\n}"
        self.task = {
            "language": "javascript",
            "path": "source.js",
            "start_line": 1,
            "line": 2,
            "diff_hunk": "@@ -1 +1,2 @@\n function f() {\n+  run()",
        }
        self.row = [1, 3, "hash", 1, 0, 0, 3, 0, 0, 0, {}]
        self.engine = Mock()
        self.engine.scan.return_value = {"language": "javascript", "rows": [self.row]}

    def test_exact_anchor_required_before_scanning(self):
        error, _ = locate(self.task, self.code.replace("run", "other"), self.engine)
        self.assertEqual(error, "unconfirmed_line")
        self.engine.scan.assert_not_called()
        self.assertEqual(locate(self.task, self.code, self.engine), (None, self.row))

    def test_reject_ambiguous_or_different_innermost_functions(self):
        for other in (self.row, [2, 2, *self.row[2:]]):
            self.engine.scan.return_value["rows"] = [self.row, other]
            error, _ = locate(self.task, self.code, self.engine)
            self.assertEqual(error, "no_single_function")

    def test_report_counts_requests_only_once_and_preserves_empty_languages(self):
        data = json.loads(REPORT.read_text())
        cases = data["cases"]
        self.assertEqual(len(cases) + sum(data["excluded"].values()), data["tasks"])
        self.assertEqual(len(cases), len({c["body"] for c in cases}))
        self.assertEqual(data["all"], summary(cases))
        self.assertEqual(data["languages"]["python"], summary([]))
        self.assertEqual(
            data["structural_categories"],
            summary([c for c in cases if c["category"] in STRUCTURAL]),
        )
        limits = rules(json.loads(OBSERVATIONS.read_text())["header"]["policy"])[0]
        for case in cases:
            self.assertEqual(case["additional"], added(case, limits))
            self.assertEqual(case["default"], bool((case["counts"] > limits).any()))


class CliParityTests(unittest.TestCase):
    def setUp(self):
        self.policy = json.loads(OBSERVATIONS.read_text())["header"]["policy"]
        self.case = {
            "language": "typescript",
            "start": 2,
            "end": 6,
            "counts": [self.policy[m] for m in METRICS],
            "local_dependency_edges": 5,
            "additional": True,
        }
        self.fn = {
            **self.policy,
            "line": 2,
            "end": 6,
            "experimental": {"local_dependency_edges": 5},
            "verdict": "continue",
            "applied_health_model": "crapy-structural-v3-language",
        }
        self.file = {"language": "tsx", "path": "a.tsx", "functions": [self.fn]}

    def test_matching_threshold_is_not_a_default_flag(self):
        check_functions(self.file, [self.case], self.policy)
        self.fn["cyclomatic"] += 1
        self.case["counts"][0] += 1
        self.fn["verdict"] = "review"
        self.case["additional"] = False
        check_functions(self.file, [self.case], self.policy)

    def test_reject_changed_measurements_model_or_decisions(self):
        for change in (
            {"end": 7},
            {"nesting": 100},
            {"applied_health_model": "crapy-structural-v3"},
            {"verdict": "review"},
            {"experimental": {"local_dependency_edges": 4}},
        ):
            file = {**self.file, "functions": [{**self.fn, **change}]}
            with self.subTest(change=change), self.assertRaises(ValueError):
                check_functions(file, [self.case], self.policy)
        with self.assertRaises(ValueError):
            check_functions(
                self.file, [{**self.case, "additional": False}], self.policy
            )
        with self.assertRaises(ValueError):
            check_functions(self.file, [self.case, self.case], self.policy)

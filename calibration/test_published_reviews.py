import json
import unittest
from unittest.mock import Mock, patch

import numpy as np
from published_reviews import (
    LANGUAGES,
    LOCK,
    REPORT,
    changed,
    comments,
    exact,
    locate,
    scores,
    sha,
)


class PublishedReviewTests(unittest.TestCase):
    def test_exact_bounds_and_ambiguous_starts(self):
        rows = [[1, 8], [1, 3], [4, 6]]
        self.assertIsNone(exact(rows, 1, None))
        self.assertIsNone(exact(rows, 1, 7))
        self.assertEqual(exact(rows, 4, None), [4, 6])
        self.assertEqual(exact(rows, 1, 3), [1, 3])

    def test_require_changed_head_line_in_range(self):
        base, head = b"a\nb\nc", b"a\nx\nc"
        self.assertTrue(changed(base, head, 2, 2))
        self.assertFalse(changed(base, head, 1, 1))
        self.assertFalse(changed(base, head, 3, 3))
        self.assertFalse(changed(base, head, 2, 4))
        self.assertFalse(changed(base, b"a\nc", 1, 2))

    def test_reject_ranges_crossing_function_boundaries(self):
        files = {("p", "a.go", "h"): b"new\nbody", ("p", "a.go", "b"): b"old\nbody"}
        row = {
            "project": "p",
            "path": "a.go",
            "head": "h",
            "base": "b",
            "language": "go",
            "first": 1,
            "last": 2,
        }
        engine = Mock()
        engine.scan.return_value = {"language": "go", "rows": [[1, 3], [2, 2]]}
        self.assertEqual(
            locate(row, files, engine, comment=True)[0], "crosses_functions"
        )

    def test_never_infer_a_human_comment_from_a_missing_marker(self):
        pr = {
            "githubPrUrl": "https://github.com/x/y/pull/42",
            "source_commit": "base",
            "target_commit": "head",
        }
        item = {
            "category": "Maintainability and Readability",
            "side": "right",
            "from_line": 1,
            "to_line": 1,
            "path": "a.go",
        }
        pr["comments"] = [
            item,
            {**item, "is_ai_comment": True},
            {**item, "is_ai_comment": False},
        ]
        with patch("published_reviews.CACHE") as folder:
            (folder / "positive.json").read_text.return_value = json.dumps([pr])
            data = list(comments())
        self.assertEqual(len(data), 1)
        self.assertEqual(data[0]["head"], "head")

    def test_no_accuracy_for_requests_alone_or_one_positive_project(self):
        selected = [
            (
                {"project": p, "label": int(p == "a")},
                [1, 42, "hash", 1, 0, 0, n, 0, 0, 0],
            )
            for p, n in [("a", 41), ("b", 40)]
        ]
        for comment in (True, False):
            report = scores(selected, np.full(7, 60), comment)
            self.assertEqual(report["limit_40_flags"], 1)
            self.assertNotIn("default", report)
            if not comment:
                self.assertEqual(report["status"], "insufficient_projects")

    def test_totals_and_independent_subset(self):
        report = json.loads(REPORT.read_text())
        self.assertEqual(report["inputs"][LOCK.name], sha(LOCK))
        requests = report["aacr_human_origin_comments"]
        self.assertEqual(set(requests), set(LANGUAGES))
        for sample in list(requests.values()) + list(report["long_method"].values()):
            self.assertEqual(
                sample["input"],
                sum(sample["excluded"].values()) + sample["unique_functions"],
            )
            self.assertLessEqual(
                sample["new_projects"]["functions"], sample["all"]["functions"]
            )
        self.assertNotIn(
            "Chart.js", report["long_method"]["javascript"]["new_projects"]["projects"]
        )

import os
import unittest
from pathlib import Path
from unittest.mock import patch

import comment


class CommentTests(unittest.TestCase):
    def setUp(self):
        self.pr = {"number": 7, "head": {"sha": "abc1234"}}
        self.source = Path("src")
        self.report = {"verdict": "continue", "files": []}

    def test_links_and_limits(self):
        finding = {
            "function": "cost",
            "file": "price list.ts",
            "line": 2,
            "metric": "parameters",
            "value": 6,
            "bound": "max",
            "limit": 5,
        }
        report = {"verdict": "review", "findings": [finding] * 11}
        body = comment.render(report, self.source, "repo", "abc", "run")
        self.assertIn("repo/blob/abc/src/price%20list.ts#L2", body)
        self.assertEqual(body.count("max 5"), 10)
        self.assertIn("Needs review", body)

    def test_missing_coverage(self):
        report = {
            "verdict": "unverified",
            "errors": ["can_ship: required metric crap unavailable"],
        }
        self.assertIn(
            "can_ship", comment.render(report, self.source, "repo", "abc", "run")
        )

    def test_cycles_and_warnings_are_visible_on_passing_checks(self):
        self.report.update(
            modules={"cycles": [["a.ts", "b.ts"]]},
            warnings=[
                {
                    "function": "f",
                    "file": "a.ts",
                    "line": 1,
                    "metric": "cyclomatic",
                    "value": 3,
                    "bound": "max",
                    "limit": 2,
                }
            ],
        )
        body = comment.render(self.report, self.source, "repo", "abc", "run")
        self.assertIn("Passed", body)
        self.assertIn("Warning", body)
        self.assertIn("Import cycle", body)

    @patch.dict(
        os.environ,
        GITHUB_REPOSITORY="org/repo",
        GITHUB_SERVER_URL="https://github.com",
        GITHUB_RUN_ID="1",
    )
    def test_comment_lifecycle(self):
        for mode, replies, operation in [
            ("true", ["newsha"], None),
            ("true", ["abc1234", "", ""], "POST"),
            ("true", ["abc1234", "81\n", ""], "PATCH"),
            ("per-commit", ["", ""], "POST"),
            ("per-commit", ["81\n", ""], "PATCH"),
        ]:
            with (
                self.subTest(mode=mode, operation=operation),
                patch.object(comment, "api", side_effect=replies) as api,
            ):
                comment.publish(self.pr, self.source, self.report, mode)
                self.assertEqual(api.call_count, len(replies))
                if not operation:
                    self.assertNotIn("body", api.call_args.kwargs)
                    continue
                self.assertIn(operation, api.call_args.args)
                if operation == "PATCH":
                    self.assertTrue(
                        api.call_args.args[0].endswith("issues/comments/81")
                    )
                marker = api.call_args.kwargs["body"].splitlines()[0]
                self.assertIn("abc1234" if mode == "per-commit" else "latest", marker)
                self.assertIn("github-actions[bot]", api.call_args_list[-2].args[-1])

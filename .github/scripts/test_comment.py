# Purpose: Test pull request comments and comparisons across commits.
# Invariants: Tests simulate GitHub API calls and keep comment history in memory.
# Verify: python3 -m unittest discover -s .github/scripts

import json
import os
import unittest
from pathlib import Path
from unittest.mock import patch

import comment


@patch.dict(
    os.environ,
    GITHUB_REPOSITORY="org/repo",
    GITHUB_SERVER_URL="https://github.com",
    GITHUB_RUN_ID="1",
)
class CommentTests(unittest.TestCase):
    def setUp(self):
        self.pr = {"number": 7, "head": {"sha": "abc1234"}}
        self.source = Path("src")
        self.report = {"verdict": "continue", "files": []}
        self.warning = {
            "function": "f",
            "file": "a.ts",
            "line": 1,
            "metric": "cyclomatic",
            "value": 3,
            "bound": "max",
            "limit": 2,
        }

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
            warnings=[self.warning],
        )
        body = comment.render(self.report, self.source, "repo", "abc", "run")
        self.assertIn("Passed", body)
        self.assertIn("Warning", body)
        self.assertIn("Import cycle", body)

    def report_for(self, risk, coverage, line=1):
        function = {
            "name": "discount",
            "cognitive": 2,
            "cyclomatic": 3,
            "nesting": 1,
            "code_lines": 3,
            "parameters": 2,
            "line": line,
            "crap": risk,
            "line_coverage": coverage,
            "identical_branches": 0,
            "verdict": "review" if risk and risk > 10 else "continue",
        }
        return {
            "files": [{"path": "price.js", "functions": [function]}],
            "verdict": function["verdict"],
            "summary": {"functions": 1},
        }

    def send(self, mode, sha, report, history, operation, refresh=False):
        entries = "\n".join(
            json.dumps([81 + i, body]) for i, body in enumerate(history)
        )
        replies = [sha, entries, sha, ""] if mode == "true" else [entries, ""]
        with patch.object(comment, "api", side_effect=replies) as api:
            comment.publish(
                {"number": 7, "head": {"sha": sha}},
                self.source,
                report,
                mode,
                refresh=refresh,
            )
            listing = api.call_args_list[1 if mode == "true" else 0]
            self.assertIn("github-actions[bot]", listing.args[-1])
            self.assertIn(operation, api.call_args.args)
            if operation == "PATCH":
                self.assertIn("issues/comments/", api.call_args.args[0])
            return api.call_args.kwargs["body"]

    def test_function_table_and_structural_changes(self):
        report = self.report_for(3, 100)
        first = self.send("per-commit", "aaaaaaa", report, [], "POST")
        self.assertIn("| Cognitive | Cyclomatic |", first)
        self.assertIn("| 2 | 3 | 2 | 100% | 3.00 |", first)
        report["files"][0]["functions"][0].update(cognitive=8, nesting=3, code_lines=12)
        second = self.send("per-commit", "bbbbbbb", report, [first], "POST")
        self.assertIn("Cognitive complexity **2 → 8**", second)
        self.assertIn("Nesting **1 → 3**", second)
        self.assertIn("Code lines **3 → 12**", second)

    def test_failed_scan_from_action_v1_1_0_starts_a_new_baseline(self):
        failed = {"verdict": "unverified", "errors": ["Invalid policy"]}
        body = self.send("true", "aaaaaaa", failed, [], "POST")
        legacy = body.split(comment.STATE)[0] + (
            '<!-- crapy-metrics-v1 [{"sha":"aaaaaaa","warnings":0,'
            '"cycles":null,"functions":{}},null] -->'
        )
        measured = self.report | {"warnings": [self.warning]}
        first = self.send("true", "bbbbbbb", measured, [legacy], "PATCH")
        self.assertNotIn("Changes since", first)
        self.assertIsNone(comment.read_state(first)[1])
        clean = self.report | {"warnings": []}
        second = self.send("true", "ccccccc", clean, [first], "PATCH")
        self.assertIn("Warnings **1 → 0**", second)

    def test_five_value_history_starts_a_new_comparison(self):
        before = self.report_for(12, 0)
        after = self.report_for(3, 100)
        old_metrics = dict(list(comment.METRICS.items())[:5])
        with patch.object(comment, "METRICS", old_metrics):
            old = self.send("per-commit", "aaaaaaa", before, [], "POST")
        first = self.send("per-commit", "bbbbbbb", after, [old], "POST")
        self.assertNotIn("Changes since", first)
        second = self.send("per-commit", "ccccccc", before, [old, first], "POST")
        self.assertIn("Changes since [bbbbbbb]", second)
        self.assertIn("CRAP **3 → 12**", second)

    def test_comparison_survives_reruns_in_both_modes(self):
        for mode in ("true", "per-commit"):
            with self.subTest(mode=mode):
                before = self.report_for(12, 0)
                after = self.report_for(3, 100, 5)
                first = self.send(mode, "aaaaaaa", before, [], "POST")
                self.assertNotIn("Changes since", first)
                second = self.send(
                    mode,
                    "bbbbbbb",
                    after,
                    [first],
                    "PATCH" if mode == "true" else "POST",
                )
                self.assertIn("CRAP **12 → 3**", second)
                self.assertIn("Line coverage **0% → 100%**", second)
                self.assertIn("Changes since [aaaaaaa]", second)
                history = [second] if mode == "true" else [first, second]
                self.assertEqual(
                    second, self.send(mode, "bbbbbbb", after, history, "PATCH")
                )
                if mode == "per-commit":
                    self.assertEqual(
                        first, self.send(mode, "aaaaaaa", before, history, "PATCH")
                    )
                third = self.send(
                    mode,
                    "ccccccc",
                    before,
                    history,
                    "PATCH" if mode == "true" else "POST",
                )
                self.assertIn("CRAP **3 → 12**", third)
                self.assertIn("Changes since [bbbbbbb]", third)

    def test_rerun_without_state_saves_current_metrics_for_the_next_commit(self):
        before = self.report_for(12, 0)
        after = self.report_for(3, 100)
        first = self.send("per-commit", "aaaaaaa", before, [], "POST")
        second = self.send("per-commit", "bbbbbbb", after, [first], "POST")
        damaged = second.split(comment.STATE)[0].rstrip()
        rerun = self.send("per-commit", "bbbbbbb", after, [first, damaged], "PATCH")
        self.assertNotIn("Changes since", rerun)
        self.assertIsNone(comment.read_state(rerun)[1])

        third = self.send("per-commit", "ccccccc", before, [first, rerun], "POST")
        self.assertIn("Changes since [bbbbbbb]", third)
        self.assertIn("CRAP **3 → 12**", third)

    def test_stale_commit_does_not_replace_latest(self):
        with patch.object(comment, "api", return_value="newsha") as api:
            comment.publish(self.pr, self.source, self.report, "true")
            api.assert_called_once()
            self.assertNotIn("body", api.call_args.kwargs)

    def test_push_during_comment_lookup_prevents_update(self):
        first = self.send("true", "aaaaaaa", self.report, [], "POST")
        replies = [self.pr["head"]["sha"], json.dumps([81, first]), "bbbbbbb"]
        with patch.object(comment, "api", side_effect=replies) as api:
            comment.publish(self.pr, self.source, self.report, "true")
            self.assertEqual(api.call_count, 3)
            self.assertEqual(api.call_args_list[0], api.call_args_list[-1])
            self.assertFalse(any("body" in call.kwargs for call in api.call_args_list))

    def test_missing_data_is_distinct_from_zero(self):
        first = self.send(
            "per-commit", "aaaaaaa", self.report_for(None, None), [], "POST"
        )
        second = self.send(
            "per-commit", "bbbbbbb", self.report_for(3, 100), [first], "POST"
        )
        self.assertIn("CRAP **n/a → 3**", second)
        self.assertIn("Line coverage **n/a → 100%**", second)

    def test_no_guess_for_unmatched_or_duplicate_names(self):
        report = self.report_for(3, 100)
        first = self.send("per-commit", "aaaaaaa", self.report_for(12, 0), [], "POST")
        report["files"][0]["path"] = "other.js"
        self.assertNotIn(
            "Changes since", self.send("per-commit", "bbbbbbb", report, [first], "POST")
        )
        report["files"][0]["path"] = "price.js"
        report["files"][0]["functions"] *= 2
        self.assertNotIn(
            "Changes since", self.send("per-commit", "bbbbbbb", report, [first], "POST")
        )

    def test_warning_and_cycle_counts(self):
        prior = {"sha": "aaaaaaa", "warnings": 1, "cycles": 1, "functions": {}}
        now = {"sha": "bbbbbbb", "warnings": 0, "cycles": 0, "functions": {}}
        lines = comment.comparison(prior, now, {}, "repo")
        self.assertIn("- Warnings **1 → 0**", lines)
        self.assertIn("- Import cycles **1 → 0**", lines)

    def test_missing_warning_count_preserves_other_comparisons(self):
        before = self.report_for(12, 0)
        after = self.report_for(3, 100)
        after["warnings"] = []
        first = self.send("true", "aaaaaaa", before, [], "POST")
        second = self.send("true", "bbbbbbb", after, [first], "PATCH")
        current, previous = comment.read_state(second)
        self.assertIsNone(previous["warnings"])
        self.assertEqual(current["warnings"], 0)
        self.assertNotIn("Warnings", second)
        self.assertIn("CRAP **12 → 3**", second)

    def test_existing_reports_and_invalid_history(self):
        first = self.send("per-commit", "aaaaaaa", self.report, [], "POST")
        legacy = first.split(comment.STATE)[0].strip()
        refreshed = self.send(
            "per-commit", "aaaaaaa", self.report, [legacy], "PATCH", refresh=True
        )
        self.assertEqual(first, refreshed)
        invalid = legacy + "\n" + comment.STATE + "invalid -->"
        self.assertNotIn(
            "Changes since",
            self.send("per-commit", "bbbbbbb", self.report, [invalid], "POST"),
        )
        with self.assertRaises(ValueError):
            self.send("per-commit", "aaaaaaa", self.report, [], "POST", refresh=True)

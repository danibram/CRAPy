# Purpose: Drop the comparison when a per-commit rerun has lost its saved history.
# Invariants: The GitHub API calls use in-memory history and never reach the network.
# Verify: python3 -I tests/acceptance/cr084_reruns.py -v
"""Render pull request comments against earlier reports that can change between runs."""

import json
import os
import runpy
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

ROOT = Path(__file__).resolve().parents[2]
COMMENT = runpy.run_path(str(ROOT / ".github/scripts/comment.py"))
STATE = COMMENT["STATE"]
WARNING = dict(function="cost", file="price.js", line=1, metric="parameters", value=6, bound="max", limit=5)


class Reruns(unittest.TestCase):
    def send(self, sha, count, history=(), mode="per-commit", method="POST"):
        entries = "\n".join(json.dumps([i, body]) for i, body in enumerate(history, 1))
        replies = [sha, entries, sha, ""] if mode == "true" else [entries, ""]
        api = Mock(side_effect=replies)
        env = dict(GITHUB_REPOSITORY="org/repo", GITHUB_SERVER_URL="https://example.invalid", GITHUB_RUN_ID="1")
        publish = COMMENT["publish"]
        report = {"verdict": "continue", "warnings": [WARNING] * count}
        with patch.dict(os.environ, env), patch.dict(publish.__globals__, api=api):
            publish({"number": 7, "head": {"sha": sha}}, ROOT / "src", report, mode)
        self.assertIn(method, api.call_args.args)
        return api.call_args.kwargs["body"]

    def check_without_comparison(self, body):
        self.assertIn("CRAPy · Passed", body)
        self.assertNotIn("Changes since", body)
        current, previous = COMMENT["read_state"](body)
        self.assertEqual((current["sha"], current["warnings"]), ("bbbbbbb", 0))
        self.assertIsNone(previous)

    def test_rerun_drops_missing_or_truncated_history(self):
        first = self.send("aaaaaaa", 1)
        second = self.send("bbbbbbb", 0, [first])
        visible, saved = second.split(STATE)
        for damage, body in (
            ("missing", visible.rstrip()),
            ("cut inside current report", visible + STATE + saved[:14]),
            ("cut inside baseline", second[:second.rindex("aaaaaaa")]),
            ("missing closing marker", second[:-4]),
        ):
            with self.subTest(damage=damage):
                rerun = self.send("bbbbbbb", 0, [first, body], method="PATCH")
                self.check_without_comparison(rerun)

    def test_rerun_rejects_an_invalid_saved_count(self):
        first = self.send("aaaaaaa", 1)
        second = self.send("bbbbbbb", 0, [first])
        current, baseline = COMMENT["read_state"](second)
        baseline["warnings"] = -1
        damaged = second.split(STATE)[0] + STATE + json.dumps([current, baseline]) + " -->"
        rerun = self.send("bbbbbbb", 0, [first, damaged], method="PATCH")
        self.check_without_comparison(rerun)

    def test_refresh_cannot_create_a_previously_absent_comparison(self):
        first = self.send("aaaaaaa", 1)
        missing = first.split(STATE)[0].rstrip()
        second = self.send("bbbbbbb", 0, [missing])
        self.check_without_comparison(second)
        refreshed = self.send("aaaaaaa", 3, [missing, second], method="PATCH")
        rerun = self.send("bbbbbbb", 0, [refreshed, second], method="PATCH")
        self.check_without_comparison(rerun)

    def test_new_commit_uses_the_previous_per_commit_report(self):
        first = self.send("aaaaaaa", 1)
        latest = self.send("ccccccc", 4, mode="true")
        second = self.send("bbbbbbb", 0, [first, latest])
        self.assertIn("Changes since [aaaaaaa]", second)
        self.assertIn("Warnings **1 → 0**", second)

    def test_intact_rerun_keeps_the_original_comparison(self):
        first = self.send("aaaaaaa", 1)
        second = self.send("bbbbbbb", 0, [first])
        refreshed = self.send("aaaaaaa", 3, [first, second], method="PATCH")
        rerun = self.send("bbbbbbb", 0, [refreshed, second], method="PATCH")
        self.assertIn("Warnings **1 → 0**", rerun)
        self.assertEqual(COMMENT["read_state"](rerun)[1]["warnings"], 1)

    def test_new_commit_rejects_an_unreadable_previous_report(self):
        first = self.send("aaaaaaa", 1)
        damaged = self.send("ccccccc", 2, [first]).split(STATE)[0] + STATE + "invalid -->"
        self.check_without_comparison(self.send("bbbbbbb", 0, [first, damaged]))

    def test_latest_mode_drops_a_truncated_comparison(self):
        first = self.send("aaaaaaa", 1, mode="true")
        second = self.send("bbbbbbb", 0, [first], mode="true", method="PATCH")
        self.assertIn("Warnings **1 → 0**", second)
        rerun = self.send("bbbbbbb", 0, [second[:-10]], mode="true", method="PATCH")
        self.check_without_comparison(rerun)


if __name__ == "__main__":
    unittest.main()

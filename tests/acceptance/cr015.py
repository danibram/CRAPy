# Purpose: Replay the E1 decision (docs/plans/validation.md) from the 45 pinned run records of CR-015.
# Invariants: Uses only the standard library and repository files; never fetches, runs an agent or publishes.
#   A missing study raises MissingStudy, never a negative decision. Records that disagree with their digest,
#   the plan or the recorded summary are rejected.
# Verify: python3 -I tests/acceptance/cr015.py -v
"""Recompute the E1 entry-point decision from research/e1.json."""

import copy
import hashlib
import json
import unittest
from collections import Counter
from pathlib import Path

BASE = Path(__file__).resolve().parents[2]
RECORD = "research/e1.json"
NOTE = "research/e1.md"
MODES = ("mcp", "skill", "hook")
BASELINE = "skill"
TASKS = 15


class MissingStudy(Exception):
    """The study has not been recorded yet; this is not a negative result."""


def check(condition, message):
    if not condition:
        raise ValueError(message)


def digest(runs):
    return hashlib.sha256(json.dumps(runs, sort_keys=True, separators=(",", ":")).encode()).hexdigest()


def tokens(run):
    """Tokens the run paid for: cache reads are excluded, as in Wuwei."""
    t = run["tokens"]
    return t["input"] + t["output"] + t["cache_write"]


def regression(run):
    return (not run["tests_pass"]) or bool(run["new_findings"])


def totals(runs):
    out = {}
    for mode in MODES:
        mine = [r for r in runs if r["mode"] == mode]
        out[mode] = {
            "runs": len(mine),
            "solved": sum(r["solved"] for r in mine),
            "regressions": sum(regression(r) for r in mine),
            "missed_edits": sum(r["missed_edits"] for r in mine),
            "tokens": sum(tokens(r) for r in mine),
            "seconds": round(sum(r["elapsed_seconds"] + r["setup_seconds"] for r in mine), 3),
            "setup_seconds": round(sum(r["setup_seconds"] for r in mine), 3),
        }
    return out


def paired(runs):
    """Per mode, against the baseline on the same task: tasks where only it solved, only the baseline did, or both tied."""
    by = {(r["task"], r["mode"]): r["solved"] for r in runs}
    tasks = sorted({r["task"] for r in runs})
    return {
        mode: {
            "wins": sum(by[t, mode] and not by[t, BASELINE] for t in tasks),
            "losses": sum(by[t, BASELINE] and not by[t, mode] for t in tasks),
            "ties": sum(by[t, mode] == by[t, BASELINE] for t in tasks),
        }
        for mode in MODES if mode != BASELINE
    }


def ratio(new, old):
    return None if old == 0 else (new - old) / old


def decide(runs):
    """E1: prefer a mode with >= 15% more solved tasks, or >= 40% fewer tokens or seconds without solving fewer.
    Reject one that adds regressions or whose gain setup time cancels. Below 5% on every measure, keep the CLI.
    Otherwise, without a qualifying mode, the outcome is inconclusive and the CLI stays the default."""
    sums = totals(runs)
    base = sums[BASELINE]
    candidates, small = [], True
    for mode in MODES:
        if mode == BASELINE:
            continue
        m = sums[mode]
        changes = [ratio(m[k], base[k]) for k in ("solved", "tokens", "seconds")]
        if any(c is None or abs(c) >= 0.05 for c in changes) and (m["solved"], m["tokens"], m["seconds"]) != (base["solved"], base["tokens"], base["seconds"]):
            small = False
        if m["regressions"] > base["regressions"]:
            continue
        gain = ratio(m["solved"], base["solved"])
        resolution = (m["solved"] > 0) if base["solved"] == 0 else gain >= 0.15
        cheaper = m["solved"] >= base["solved"] and (
            (base["tokens"] and m["tokens"] <= 0.6 * base["tokens"]) or (base["seconds"] and m["seconds"] <= 0.6 * base["seconds"])
        )
        if resolution or cheaper:
            candidates.append(mode)
    if candidates:
        best = sorted(candidates, key=lambda mode: (-sums[mode]["solved"], sums[mode]["tokens"]))[0]
        return {"outcome": "selected", "default": best}
    if small:
        return {"outcome": "selected", "default": BASELINE}
    return {"outcome": "inconclusive", "default": BASELINE}


def load(base=BASE):
    path = base / RECORD
    if not path.exists():
        raise MissingStudy(f"{RECORD} is missing")
    return json.loads(path.read_text())


def replay(record):
    runs = record["runs"]
    check(len(runs) == 3 * TASKS, f"{len(runs)} runs recorded, E1 needs {3 * TASKS}")
    check(record["runs_sha256"] == digest(runs), "the runs do not match their digest")
    tasks = Counter(r["task"] for r in runs)
    check(len(tasks) == TASKS and set(tasks.values()) == {3}, "each of the 15 tasks needs one run per mode")
    for task in tasks:
        check({r["mode"] for r in runs if r["task"] == task} == set(MODES), f"{task} lacks a mode")
    check(Counter((r["mode"], r["position"]) for r in runs) == {(m, p): 5 for m in MODES for p in range(3)},
          "the mode order is not rotated evenly")
    check(len({r["prompt_sha256"] for r in runs if r["task"] == next(iter(tasks))}) == 1, "modes got different prompts")
    check(len({r["model"] for r in runs}) == 1 and len({r["crapy_version"] for r in runs}) == 1, "one model and one CRAPy for every run")
    for r in runs:
        check(r["solved"] == (r["tests_pass"] and r["target_cleared"] and not r["new_findings"]), f"run {r['order']}: solved disagrees with its parts")
    check(record["totals"] == totals(runs), "recorded totals differ from the runs")
    check(record["paired"] == paired(runs), "recorded paired outcomes differ from the runs")
    decision = decide(runs)
    check(record["decision"] == decision, f"recorded decision {record['decision']}, replay gives {decision}")
    return decision


def run(order, task, mode, position, solved=True, tokens_in=1000, seconds=60.0):
    return {
        "order": order, "task": task, "language": "typescript", "mode": mode, "position": position, "agent": "claude",
        "model": "m", "crapy_version": "CRAPy 0.2.1", "prompt_sha256": task, "setup_seconds": 1.0,
        "elapsed_seconds": seconds, "tokens": {"input": tokens_in, "output": 100, "cache_read": 5000, "cache_write": 0},
        "usd": 0.1, "turns": 5, "exit_code": 0, "is_error": False, "permission_denials": 0, "tests_pass": solved,
        "target_cleared": solved, "new_findings": [], "missed_edits": 0, "changed_files": ["a.ts"], "solved": solved,
        "started_at": "2026-12-21T00:00:00Z",
    }


def synthetic(adjust=None):
    runs, order = [], 0
    for i in range(TASKS):
        for position, mode in enumerate(MODES[i % 3:] + MODES[:i % 3]):
            order += 1
            runs.append(run(order, f"t{i:02d}", mode, position))
    for r in runs:
        if adjust:
            adjust(r)
    return runs


class Rule(unittest.TestCase):
    def test_equal_modes_keep_the_cli(self):
        self.assertEqual(decide(synthetic()), {"outcome": "selected", "default": "skill"})

    def test_fifteen_percent_more_solved_selects_the_mode(self):
        def adjust(r):
            r["solved"] = r["tests_pass"] = r["target_cleared"] = not (r["mode"] != "hook" and r["task"] in {"t00", "t01", "t02"})
        self.assertEqual(decide(synthetic(adjust)), {"outcome": "selected", "default": "hook"})

    def test_forty_percent_fewer_tokens_selects_the_mode(self):
        def adjust(r):
            if r["mode"] == "mcp":
                r["tokens"]["input"] = 500
        self.assertEqual(decide(synthetic(adjust))["default"], "mcp")

    def test_cheaper_but_solving_less_is_not_selected(self):
        def adjust(r):
            if r["mode"] == "mcp":
                r["tokens"]["input"] = 100
                if r["task"] == "t00":
                    r["solved"] = r["tests_pass"] = r["target_cleared"] = False
        self.assertEqual(decide(synthetic(adjust))["default"], "skill")

    def test_a_mode_that_adds_regressions_is_rejected(self):
        def adjust(r):
            if r["mode"] == "hook":
                r["elapsed_seconds"] = 10.0
                if r["task"] == "t03":
                    r["new_findings"] = ["a.ts:1 f cyclomatic 9 -> 11 (limit 10)"]
                    r["solved"] = False
        self.assertNotEqual(decide(synthetic(adjust))["default"], "hook")

    def test_setup_time_can_cancel_a_latency_gain(self):
        def adjust(r):
            if r["mode"] == "hook":
                r["elapsed_seconds"] = 20.0
                r["setup_seconds"] = 45.0
        self.assertEqual(decide(synthetic(adjust)), {"outcome": "inconclusive", "default": "skill"})

    def test_cache_reads_do_not_count_as_tokens(self):
        def adjust(r):
            if r["mode"] == "mcp":
                r["tokens"]["cache_read"] = 10 ** 7
        self.assertEqual(decide(synthetic(adjust)), {"outcome": "selected", "default": "skill"})


class Record(unittest.TestCase):
    def test_replay_recomputes_the_recorded_decision(self):
        decision = replay(load())
        self.assertIn(decision["outcome"], {"selected", "inconclusive"})

    def test_the_note_states_the_outcome_and_the_counts(self):
        record = load()
        note = (BASE / NOTE).read_text()
        self.assertIn(record["decision"]["outcome"], note)
        for mode in MODES:
            self.assertIn(f"{record['totals'][mode]['solved']} of 15", note)

    def test_a_missing_study_is_not_a_negative_result(self):
        with self.assertRaises(MissingStudy):
            load(BASE / "no-such-dir")

    def test_wrong_totals_are_rejected(self):
        record = copy.deepcopy(load())
        record["runs"].pop()
        record["runs_sha256"] = digest(record["runs"])
        with self.assertRaises(ValueError):
            replay(record)

    def test_a_tampered_run_is_rejected(self):
        record = copy.deepcopy(load())
        record["runs"][0]["tokens"]["input"] += 1
        with self.assertRaises(ValueError):
            replay(record)

    def test_a_changed_decision_is_rejected(self):
        record = copy.deepcopy(load())
        record["decision"] = {"outcome": "selected", "default": "hook" if record["decision"]["default"] != "hook" else "mcp"}
        with self.assertRaises(ValueError):
            replay(record)


if __name__ == "__main__":
    unittest.main()

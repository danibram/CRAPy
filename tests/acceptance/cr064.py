# Purpose: Replay the CR-064 recalibration from its locked projects, drawn functions and blind votes.
# Invariants: Uses only the standard library and repository files; never fetches, scans or asks a model.
#   Two models vote on every function and a third only where they split; no majority counts as not actionable.
#   The failed first round stays in the record. A missing file raises MissingStudy, never a negative decision.
# Verify: python3 -I tests/acceptance/cr064.py -v
"""Recompute the counts, the choice and both confirmation rounds of the recalibration."""

import copy
import hashlib
import itertools
import json
import random
import re
import unittest
from collections import Counter, defaultdict
from pathlib import Path

BASE = Path(__file__).resolve().parents[2]
PROJECTS = "research/recalibration-projects.json"
RESULT = "research/recalibration.json"
NOTE = "research/recalibration.md"
SAMPLES = {"tune": 192, "confirm-1": 100, "confirm-2": 100, "mild": 37}
LANGUAGES = ("go", "javascript", "python", "rust", "typescript")
METRICS = ("cyclomatic", "cognitive", "parameters", "code_lines", "nesting", "max_boolean_operators", "identical_branches", "fan_out")
ROW = ("project", "path", "function", "line", "end", "measures", "body")
REVIEWERS = {"opus": "claude-opus-5-6", "astra": "gpt-6.3-astra", "sonnet": "claude-sonnet-5-6"}
LABELS = ("actionable", "noise", "parser_error")
SEED = 437
FIRST = {"cognitive": 15, "code_lines": 80, "long_needs_cognitive": 5, "nesting": 4, "identical_branches": 0,
         "cyclomatic": None, "parameters": None, "max_boolean_operators": None}
FINAL = {**FIRST, "cognitive": 20}
BEFORE = {"cognitive": 15, "code_lines": 60, "long_needs_cognitive": -1, "nesting": 4, "identical_branches": 0,
          "cyclomatic": 10, "parameters": 5, "max_boolean_operators": 3}
FAMILY = [
    {**FIRST, "cognitive": c, "code_lines": lines, "long_needs_cognitive": flat,
     "cyclomatic": 20 if cyc else None, "parameters": 5 if par else None, "max_boolean_operators": 3 if boo else None}
    for c, lines, flat, cyc, par, boo in itertools.product((15, 20, 25), (60, 80, 100), (-1, 5, 10), (0, 1), (0, 1), (0, 1))
]
BANDS = {"16-18": (16, 18), "19-22": (19, 22), "23-30": (23, 30), "31+": (31, 10**9)}


class MissingStudy(Exception):
    """The record has not been written yet; this is not a negative result."""


def check(condition, message):
    if not condition:
        raise ValueError(message)


def read(name, base=BASE):
    path = base / name
    if not path.exists():
        raise MissingStudy(f"{name} is missing")
    return json.loads(path.read_text())


def digest(value):
    return hashlib.sha256(json.dumps(value, separators=(",", ":"), sort_keys=True).encode()).hexdigest()


def functions_file(name):
    return f"research/recalibration-{name}.json"


def votes_file(name):
    return f"research/recalibration-{name}-votes.json"


def flags(measures, policy):
    if measures["code_lines"] > policy["code_lines"] and measures["cognitive"] > policy["long_needs_cognitive"]:
        return True
    plain = ("cognitive", "nesting", "identical_branches", "cyclomatic", "parameters", "max_boolean_operators")
    return any(policy[name] is not None and measures[name] > policy[name] for name in plain)


def belongs(name, measures):
    """Whether a function could be drawn for a sample."""
    if name == "mild":
        return 15 < measures["cognitive"] <= 20 and not flags(measures, FINAL)
    return flags(measures, {"tune": BEFORE, "confirm-1": FIRST, "confirm-2": FINAL}[name])


def draw(functions, per_language):
    """Alternate the projects of each language in seeded order, one body once, until the quota or the end."""
    rng = random.Random(SEED)
    pools = defaultdict(dict)
    for item in sorted(functions, key=lambda f: (f["language"], f["project"], f["path"], f["line"], f["end"])):
        pools[item["language"]].setdefault(item["project"], []).append(item)
    picked = []
    for language in sorted(pools):
        queues = [pools[language][name] for name in sorted(pools[language])]
        for queue in queues:
            rng.shuffle(queue)
        seen, taken = set(), []
        while any(queues) and len(taken) < per_language:
            for queue in queues:
                while queue and queue[0]["body"] in seen:
                    queue.pop(0)
                if queue and len(taken) < per_language:
                    seen.add(queue[0]["body"])
                    taken.append(queue.pop(0))
        picked += taken
    rng.shuffle(picked)
    return picked


def draw_hundred(functions):
    """Raise the quota from 20 until the languages together give one hundred."""
    for quota in range(20, len(functions) + 20):
        picked = draw(functions, quota)
        if len(picked) >= 100:
            return picked[:100]
    raise ValueError("fewer than one hundred functions")


def known():
    pilot = read("research/pilot-inputs.json")
    repos = [p["provenance"]["repository"] for p in pilot["projects"]]
    names, ids = {r["full_name"].casefold() for r in repos}, {r["id"] for r in repos}
    for name, record in pilot["identities"].items():
        names.add(name.casefold())
        for identity in (record, record["parent"]):
            if identity:
                names.add(identity["nameWithOwner"].casefold())
                ids.add(identity["databaseId"])
    return names, ids


def replay_projects(record):
    projects = record["projects"]
    names, ids = known()
    check(len({p["project"].casefold() for p in projects}) == len(projects) == 30, "thirty different projects")
    check(not {p["project"].casefold() for p in projects} & names, "a project from an earlier study")
    check(not {p["repository_id"] for p in projects} & ids, "a renamed project from an earlier study")
    split = Counter((p["language"], p["sample"]) for p in projects)
    check(split == {(lang, name): 2 for lang in LANGUAGES for name in ("tune", "confirm-1", "confirm-2")}, "two projects per language and sample")
    for p in projects:
        check(p["fork"] is False and p["roots"], f"{p['project']}: a fork or no source root")
        check(re.fullmatch("[0-9a-f]{40}", p["revision"]) and p["url"].endswith("/" + p["revision"]), "bad revision")
        check(all(re.fullmatch("[0-9a-f]{64}", p[key]) for key in ("archive_sha256", "files_sha256")), "bad digest")
        check(0 < p["eligible"] == p["parsed"] + len(p["rejected"]), f"{p['project']}: a lost file")
    check(record["projects_sha256"] == digest(projects), "the lock changed after it was written")
    return {p["project"]: p for p in projects}


def replay_functions(name, projects):
    record = read(functions_file(name))
    functions = []
    for number, row in enumerate(record["functions"], 1):
        item = dict(zip(ROW, row, strict=True))
        item["measures"] = dict(zip(METRICS, item["measures"], strict=True))
        project = projects[item["project"]]
        check(project["sample"] == ("confirm-2" if name == "mild" else name), f"{item['project']} belongs to another sample")
        check(belongs(name, item["measures"]) and item["line"] <= item["end"], f"{name} {number}: not a candidate")
        functions.append({"id": f"{name}-{number:03d}", "language": project["language"], **item})
    check(len(functions) == SAMPLES[name], f"{name}: wrong size")
    check(len({(f["language"], f["body"]) for f in functions}) == len(functions), f"{name}: a repeated body")
    check(record["functions_sha256"] == digest(record["functions"]), f"{name}: the functions changed")
    return functions


def settle(votes):
    """The label with two votes, or None."""
    label, count = Counter(vote[0] for vote in votes.values()).most_common(1)[0]
    return label if count > 1 else None


def replay_votes(record, functions):
    votes = record["votes"]
    check(list(votes) == [f["id"] for f in functions], "one entry per function, in draw order")
    for name, mine in votes.items():
        split = mine["opus"][0] != mine["astra"][0]
        check(set(mine) == (set(REVIEWERS) if split else {"opus", "astra"}), f"{name}: wrong reviewers")
        check(all(label in LABELS and reason.strip() for label, reason in mine.values()), f"{name}: bad vote")
    check(record["votes_sha256"] == digest(votes), "the votes changed after they were recorded")
    check(record["prompt_sha256"] == hashlib.sha256(record["prompt"].encode()).hexdigest(), "another prompt")
    return votes


def count(functions, votes, policy=None):
    chosen = [f["id"] for f in functions if policy is None or flags(f["measures"], policy)]
    final = Counter(settle(votes[i]) or "no_majority" for i in chosen)
    return {
        "flagged": len(chosen),
        "actionable": final["actionable"],
        "noise": final["noise"],
        "other": len(chosen) - final["actionable"] - final["noise"],
        "actionable_without_tiebreak": sum(votes[i]["opus"][0] == votes[i]["astra"][0] == "actionable" for i in chosen),
    }


def choose(functions, votes):
    """Most actionable among policies with 75% precision and 60 functions; then precision, fewer rules, lower limits."""
    best = None
    for policy in FAMILY:
        got = count(functions, votes, policy)
        if got["flagged"] < 60 or got["actionable"] < 0.75 * got["flagged"]:
            continue
        rules = sum(value is not None for value in policy.values())
        limits = (policy["cognitive"], policy["code_lines"], policy["long_needs_cognitive"])
        rank = (-got["actionable"], -got["actionable"] / got["flagged"], rules, limits)
        if best is None or rank < best[0]:
            best = rank, policy
    return best and best[1]


def coverage(projects, name):
    out = {lang: [0, 0] for lang in LANGUAGES}
    for p in projects.values():
        if p["sample"] == name:
            out[p["language"]][0] += p["parsed"]
            out[p["language"]][1] += p["eligible"]
    return out


def gate(counts, parsed):
    passes = counts["actionable"] >= 70 and counts["noise"] <= 35 and all(a / b >= 0.99 for a, b in parsed.values())
    return {**counts, "coverage": parsed, "passes": passes}


def bands(samples):
    """How often a function deserved a change, by cognitive complexity, over every labeled function."""
    out = {}
    for name, (low, high) in BANDS.items():
        inside = [settle(votes[f["id"]]) for functions, votes in samples for f in functions if low <= f["measures"]["cognitive"] <= high]
        out[name] = [sum(label == "actionable" for label in inside), len(inside)]
    return out


def result(projects, samples):
    tune, first, second, mild = (samples[name] for name in SAMPLES)
    return {
        "before": BEFORE,
        "first": {"policy": choose(*tune), "tune": count(*tune, FIRST), "confirm": gate(count(*first), coverage(projects, "confirm-1"))},
        "final": {"policy": FINAL, "tune": count(*tune, FINAL), "confirm-1": count(*first, FINAL),
                  "confirm": gate(count(*second), coverage(projects, "confirm-2"))},
        "tune": count(*tune),
        "mild": count(*mild),
        "bands_round_1": bands([tune, first]),
        "bands_round_2": bands([second, mild]),
    }


def load(names=tuple(SAMPLES)):
    projects = replay_projects(read(PROJECTS))
    return projects, {name: replay_functions(name, projects) for name in names}


class Functions(unittest.TestCase):
    def test_the_projects_and_the_drawn_functions_replay(self):
        projects, samples = load()
        self.assertEqual({name: len(f) for name, f in samples.items()}, SAMPLES)
        for name in ("tune", "confirm-1", "confirm-2"):
            for parsed, eligible in coverage(projects, name).values():
                self.assertGreaterEqual(parsed / eligible, 0.99)

    def test_a_known_project_or_a_lost_file_is_caught(self):
        for change in (
            lambda p: p[0].update(project="sharkdp/hyperfine"),
            lambda p: p[0].update(sample="confirm-1" if p[0]["sample"] == "tune" else "tune"),
            lambda p: p[0].update(parsed=p[0]["parsed"] - 1),
            lambda p: p[0].update(fork=True),
        ):
            record = copy.deepcopy(read(PROJECTS))
            change(record["projects"])
            record["projects_sha256"] = digest(record["projects"])
            with self.assertRaises(ValueError):
                replay_projects(record)

    def test_the_draw_alternates_projects_and_repeats_with_the_seed(self):
        items = [{"language": "go", "project": p, "path": "a", "line": n, "end": n, "body": f"{p}{n}"} for p, size in (("a", 100), ("b", 5)) for n in range(size)]
        self.assertEqual(draw(items, 40), draw(items[::-1], 40))
        self.assertEqual(Counter(i["project"] for i in draw(items, 40)), {"a": 35, "b": 5})
        self.assertEqual(len(draw([{**i, "body": "same"} for i in items], 40)), 1)
        self.assertEqual(len(draw_hundred(items)), 100)

    def test_a_missing_study_is_not_a_negative_result(self):
        with self.assertRaises(MissingStudy):
            read(PROJECTS, BASE / "no-such-dir")

    def test_nothing_local_is_recorded(self):
        for path in sorted((BASE / "research").glob("recalibration*")):
            for word in ("/Users/", "/private/", "/var/folders", "session_id"):
                self.assertNotIn(word, path.read_text(), path.name)


class Votes(unittest.TestCase):
    names = ("tune",)

    def test_the_votes_replay(self):
        for name, functions in load(self.names)[1].items():
            self.assertEqual(len(replay_votes(read(votes_file(name)), functions)), SAMPLES[name])

    def test_changed_votes_are_caught(self):
        functions = load(self.names)[1][self.names[0]]
        first = functions[0]["id"]
        for change in (lambda r: r["votes"].pop(first), lambda r: r["votes"][first].update(opus=["noise", "Another."]), lambda r: r.update(prompt="x")):
            record = copy.deepcopy(read(votes_file(self.names[0])))
            change(record)
            with self.assertRaises(ValueError):
                replay_votes(record, functions)


class Result(Votes):
    names = tuple(SAMPLES)

    def test_the_result_replays(self):
        projects, samples = load()
        voted = {name: (f, replay_votes(read(votes_file(name)), f)) for name, f in samples.items()}
        self.assertEqual(len({read(votes_file(name))["prompt_sha256"] for name in SAMPLES}), 1)
        recorded = read(RESULT)
        self.assertEqual({k: recorded[k] for k in recorded if k != "reviewers"}, result(projects, voted))
        self.assertEqual(recorded["reviewers"], {name: {"model": model, "effort": "high"} for name, model in REVIEWERS.items()})
        self.assertEqual(recorded["first"]["policy"], FIRST)
        self.assertFalse(recorded["first"]["confirm"]["passes"])
        self.assertTrue(recorded["final"]["confirm"]["passes"])
        self.assertEqual((recorded["first"]["confirm"]["actionable"], recorded["final"]["confirm"]["actionable"]), (60, 76))

    def test_the_note_tells_both_rounds(self):
        note = (BASE / NOTE).read_text()
        for word in ("60", "76", "56", "47", "AI", "round", "without a tiebreak"):
            self.assertIn(word, note)
        self.assertIn("recalibration.md", (BASE / "docs/plans/validation.md").read_text())
        self.assertIn("recalibration.md", (BASE / "research/README.md").read_text())


if __name__ == "__main__":
    unittest.main()

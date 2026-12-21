# Purpose: Replay the CR-022 scan and the blind draw of 100 findings from repository records.
# Invariants: Uses only the standard library and repository files; never fetches, scans or labels.
#   The eligible files come from the CR-021 lock and nothing leaves the denominator. A missing record
#   raises MissingStudy, never a negative decision. This proof draws; it does not judge a finding.
# Verify: python3 -I tests/acceptance/cr022_draw.py -v
"""Recompute E4 coverage, the independent population and the seeded sample."""

import copy
import csv
import hashlib
import json
import os
import random
import unittest
from collections import Counter, defaultdict
from pathlib import Path

BASE = Path(__file__).resolve().parents[2]
SCAN = "research/e4-scan.json"
SAMPLE = "research/e4-sample.json"
SEED = 437
SIZE = 100
BASELINE = "v0.2.1"
CANDIDATES = [("v0.2.1", "v2"), ("v0.3", "v2"), ("v0.3-health-v3", "v3"), ("v0.3-health-v3-language", "v3-language")]
RELEASE = "36c35b017103415fb7ec2a3f3e34df32b19c6cd0362e19ee1040250ea11d9628"
ITEM = {"id", "language", "project", "path", "function", "line", "start", "end", "rule", "value", "limit", "raised_by"}
FORM = ITEM - {"project", "path", "raised_by"} | {"source"}
LOCK_COVERAGE = {"typescript": [305, 312], "python": [34, 34], "go": [37, 37], "rust": [40, 40]}


class MissingStudy(Exception):
    """The scan has not been recorded yet; this is not a negative result."""


def check(condition, message):
    if not condition:
        raise ValueError(message)


def read(name, base=BASE):
    path = base / name
    if not path.exists():
        raise MissingStudy(f"{name} is missing")
    return json.loads(path.read_text())


def lock(base=BASE):
    """The CR-021 projects, each with its language, name and locked file rows."""
    with (base / "calibration/pilot.tsv").open() as stream:
        rows = list(csv.DictReader(stream, delimiter="\t"))
    projects = json.loads((base / "research/pilot-inputs.json").read_text())["projects"]
    return [{"language": r["language"], "project": r["project"], **p} for r, p in zip(rows, projects, strict=True)]


def novel_bodies(projects):
    """(project, path) to the line ranges the lock counts as independent, first occurrence in lock order."""
    seen, novel = defaultdict(set), defaultdict(list)
    for p in projects:
        prior = set(p["matched_prior"])
        for path, _, _, _, functions in p["files"]:
            for start, end, body, lines in functions:
                if body and lines > 0 and body not in prior and body not in seen[p["language"]]:
                    novel[p["project"], path].append((start, end))
                if body:
                    seen[p["language"]].add(body)
    return novel


def body_of(ranges, line):
    """The innermost locked function that holds the line."""
    inside = [(end - start, start, end) for start, end in ranges if start <= line <= end]
    return min(inside)[1:] if inside else None


def population(candidate, projects):
    """Findings of one candidate inside independent bodies: (language, project, path, function, line, rule)."""
    novel = novel_bodies(projects)
    found = []
    for p, scan in zip(projects, candidate["projects"], strict=True):
        ranges = {path: [(s, e) for s, e, _, _ in functions] for path, _, _, _, functions in p["files"]}
        for path, function, line, rule, _, _ in scan["findings"]:
            if body_of(ranges[path], line) in novel[p["project"], path]:
                found.append((p["language"], p["project"], path, function, line, rule))
    return sorted(set(found))


def draw(findings):
    """One finding per language, project and rule on each pass, in a seeded order, until there are 100."""
    rng = random.Random(SEED)
    strata = defaultdict(list)
    for finding in sorted(findings):
        strata[finding[0], finding[1], finding[5]].append(finding)
    order = sorted(strata)
    for key in order:
        rng.shuffle(strata[key])
    rng.shuffle(order)
    picked = []
    while len(picked) < SIZE:
        check(any(strata.values()), "fewer than 100 findings to draw")
        for key in order:
            if strata[key] and len(picked) < SIZE:
                picked.append(strata[key].pop(0))
    rng.shuffle(picked)
    return picked


def coverage(candidate, projects):
    out = {}
    for p, scan in zip(projects, candidate["projects"], strict=True):
        parsed, eligible = out.get(p["language"], [0, 0])
        out[p["language"]] = [parsed + len(p["files"]) - len(scan["rejected"]), eligible + len(p["files"])]
    return out


def replay_scan(scan, projects):
    """Checks every candidate against the lock and returns which ones raised each independent finding."""
    check([(c["name"], c["health_model"]) for c in scan["candidates"]] == CANDIDATES, "the four candidates, in order")
    check(scan["binaries"][BASELINE]["archive_sha256"] == RELEASE, "0.2.1 is not the published macOS ARM64 archive")
    check(len(scan["binaries"]["v0.3"]["revision"]) == 40, "v0.3 needs its full source revision")
    raised = {}
    for candidate in scan["candidates"]:
        for p, found in zip(projects, candidate["projects"], strict=True):
            check(found["project"] == p["project"], "projects out of lock order")
            check(found["eligible_sha256"] == p["eligible_sha256"], f"{p['project']}: another eligible file list")
            eligible = {f[0] for f in p["files"]}
            check({r[0] for r in found["rejected"]} <= eligible, "a rejected file is not eligible")
            check({f[0] for f in found["findings"]} <= eligible, "a finding outside the eligible files")
            check(found["findings"] == sorted(found["findings"]), "findings out of order")
        check(candidate["coverage"] == coverage(candidate, projects), f"{candidate['name']}: wrong coverage")
        mine = population(candidate, projects)
        check(candidate["population"] == len(mine), f"{candidate['name']}: wrong population")
        for finding in mine:
            raised.setdefault(finding, []).append(candidate["name"])
    locked = [sorted(f[0] for f in p["files"] if f[2] != "parsed") for p in projects]
    check([[r[0] for r in found["rejected"]] for found in scan["candidates"][0]["projects"]] == locked,
          "0.2.1 rejects other files than the lock")
    return raised


def replay_sample(scan, sample, projects):
    raised = replay_scan(scan, projects)
    check(sample["seed"] == SEED, "another seed")
    items = sample["findings"]
    keys = [(i["language"], i["project"], i["path"], i["function"], i["line"], i["rule"]) for i in items]
    check(keys == draw(raised), "the sample is not the seeded draw")
    check([i["id"] for i in items] == [f"E4-{n:03d}" for n in range(1, SIZE + 1)], "ids are 001 to 100 in draw order")
    ranges = {(p["project"], f[0]): [(s, e) for s, e, _, _ in f[4]] for p in projects for f in p["files"]}
    for item, key in zip(items, keys, strict=True):
        check(item["raised_by"] == raised[key], f"{item['id']}: wrong candidates")
        check([item["start"], item["end"]] == list(body_of(ranges[item["project"], item["path"]], item["line"])),
              f"{item['id']}: wrong function range")
        measured = [f[4:] for c in scan["candidates"] if c["name"] in item["raised_by"] for p in c["projects"]
                    if p["project"] == item["project"] for f in p["findings"]
                    if f[:4] == [item["path"], item["function"], item["line"], item["rule"]]]
        check([item["value"], item["limit"]] in measured, f"{item['id']}: another value or limit")
    return len(items)


class Draw(unittest.TestCase):
    def setUp(self):
        self.projects = lock()

    def test_the_lock_still_gives_2824_independent_bodies(self):
        self.assertEqual(sum(len(r) for r in novel_bodies(self.projects).values()), 2824)

    def test_the_draw_spreads_over_strata_and_repeats_with_the_seed(self):
        findings = [(lang, "p", f"{n}", "f", n, rule) for lang, count in (("a", 150), ("b", 10)) for n in range(count) for rule in ("x", "y")]
        first = draw(findings)
        self.assertEqual(first, draw(list(reversed(findings))))
        self.assertEqual(len(set(first)), SIZE)
        self.assertEqual(Counter((f[0], f[5]) for f in first), {("a", "x"): 40, ("a", "y"): 40, ("b", "x"): 10, ("b", "y"): 10})

    def test_too_few_findings_are_an_error(self):
        with self.assertRaises(ValueError):
            draw([("a", "p", "f", "f", 1, "x")])


def no_local_paths(case, name):
    text = json.dumps(read(name))
    for word in ("/Users/", "/private/", "/var/folders"):
        case.assertNotIn(word, text)


class Scan(unittest.TestCase):
    def setUp(self):
        self.projects = lock()

    def test_the_scan_replays_over_the_locked_files(self):
        self.assertGreaterEqual(len(replay_scan(read(SCAN), self.projects)), SIZE)
        no_local_paths(self, SCAN)

    def test_the_baseline_coverage_is_the_one_cr021_locked(self):
        self.assertEqual(read(SCAN)["candidates"][0]["coverage"], LOCK_COVERAGE)

    def test_a_missing_study_is_not_a_negative_result(self):
        with self.assertRaises(MissingStudy):
            read(SCAN, BASE / "no-such-dir")

    def test_dropping_a_rejected_file_is_caught(self):
        scan = copy.deepcopy(read(SCAN))
        scan["candidates"][1]["projects"][0]["rejected"].append(["src/no-such-file.ts", "parser rejected ERROR"])
        with self.assertRaises(ValueError):
            replay_scan(scan, self.projects)
        scan = copy.deepcopy(read(SCAN))
        scan["candidates"][0]["projects"][0]["rejected"].pop()
        with self.assertRaises(ValueError):
            replay_scan(scan, self.projects)

    def test_a_removed_finding_is_caught(self):
        scan = copy.deepcopy(read(SCAN))
        candidate = scan["candidates"][1]
        path, function, line, rule = population(candidate, self.projects)[0][2:]
        for found in candidate["projects"]:
            found["findings"] = [f for f in found["findings"] if f[:4] != [path, function, line, rule]]
        with self.assertRaises(ValueError):
            replay_scan(scan, self.projects)


class Sample(unittest.TestCase):
    def setUp(self):
        self.projects = lock()

    def test_the_sample_is_the_seeded_draw(self):
        self.assertEqual(replay_sample(read(SCAN), read(SAMPLE), self.projects), SIZE)

    def test_a_swapped_or_relabeled_sample_is_caught(self):
        sample = copy.deepcopy(read(SAMPLE))
        items = sample["findings"]
        items[0], items[1] = items[1], items[0]
        with self.assertRaises(ValueError):
            replay_sample(read(SCAN), sample, self.projects)
        sample = copy.deepcopy(read(SAMPLE))
        sample["findings"][0]["value"] += 1
        with self.assertRaises(ValueError):
            replay_sample(read(SCAN), sample, self.projects)

    def test_the_sample_holds_no_local_path_and_no_label(self):
        no_local_paths(self, SAMPLE)
        for item in read(SAMPLE)["findings"]:
            self.assertEqual(set(item), ITEM)


@unittest.skipUnless("E4_PACKET" in os.environ, "needs the packet written from the pinned archives")
class Packet(unittest.TestCase):
    def test_the_forms_show_the_code_and_hide_where_it_comes_from(self):
        forms = [json.loads(line) for line in Path(os.environ["E4_PACKET"]).read_text().splitlines()]
        items = read(SAMPLE)["findings"]
        self.assertEqual([f["id"] for f in forms], [i["id"] for i in items])
        for form, item in zip(forms, items, strict=True):
            self.assertEqual(set(form), FORM, form["id"])
            for key in ("language", "function", "line", "rule", "value", "limit", "start", "end"):
                self.assertEqual(form[key], item[key], f"{form['id']} {key}")
            shown = [int(row.split("|", 1)[0]) for row in form["source"].splitlines()]
            self.assertEqual(shown, list(range(shown[0], shown[-1] + 1)), "numbered lines without gaps")
            self.assertLessEqual(shown[0], max(1, item["start"] - 20), "20 lines of context before")
            self.assertGreaterEqual(shown[-1], item["end"], "the whole function")
            text = json.dumps({key: value for key, value in form.items() if key != "source"})
            for hidden in (item["project"], item["path"], "raised_by", "v0.2.1", "v0.3"):
                self.assertNotIn(hidden, text, f"{form['id']} shows {hidden}")


if __name__ == "__main__":
    unittest.main()

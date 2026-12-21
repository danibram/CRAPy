# Purpose: Replay CR-021 decisions from the pinned records.
# Invariants: Check project order and same-language overlap independently of the generator.
# Verify: python3 -I tests/acceptance/cr021.py
"""Replay CR-021 from repository records using only the standard library."""

import copy
import csv
import hashlib
import io
import json
import re
import tomllib
import unittest
from collections import Counter, defaultdict
from pathlib import Path

BASE = Path(__file__).resolve().parents[2]
REPORT = "research/pilot-inputs.json"
PIN = "8043b894c41b2fbbae17b04c39da91d8c27d44ce4a37f5d148f1f34fccf0f8cb"
IDENTITY_PIN = "f342acf9d005b3104f24d233dd56657d78068ec23144d32045dd2b4aba56f9b5"
MANIFESTS = [f"calibration/{name}.tsv" for name in (
    "ai-strict", "confirmation", "corpus", "warning-followup", "warning-study", "warning-typescript"
)]
AUDITS = ["research/review-observations.json", "research/review-requests.json"]
EXPECTED = [
    ("typescript", "kysely-org/kysely", "ed80b2c83e179a1eed486a4a7483a5785eeff776", "src", 305, "d1285f51f8316f595fcaeb0d1e544cd537c8e49f3e90fab8a8f982209ef459a1"),
    ("typescript", "unjs/ofetch", "1dbc37fd1ceab832fc7c90cad81b1091c95ba563", "src", 7, "f649576fa797ea7bc289f387d319f760da6e54a68630732773fa9d10de0dd8fb"),
    ("python", "fastapi/typer", "22c3b597b15ea3d154108adaff709ac3de299fcb", "typer", 34, "a3807632a6aa80f14130cd3e7fcc88ad0c72353f432f55daba7f5f859d72a47e"),
    ("go", "charmbracelet/lipgloss", "86d5f7af77b19fd9900cbc6d46ea23dd40ea0d55", ".", 37, "18bc33b024b631914c9de689658a91a9e72fbf5467b41964c200579c33d59207"),
    ("rust", "sharkdp/hyperfine", "c5161524980522320c7d3425e714cc0965a869a5", "src", 40, "91995eb206df2d2e3292927f1e7acb14d7fb7586cea3b6f5ff8ac8723b6f97cf"),
]
LANGUAGES = {item[0] for item in EXPECTED}


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def read(path):
    return (BASE / path).read_bytes()


def tsv(raw):
    return list(csv.DictReader(io.StringIO(raw.decode()), delimiter="\t"))


def check(condition, message):
    if not condition:
        raise ValueError(message)


def verify_pin(raw):
    check(sha(raw) == PIN, "Pilot record digest mismatch")


def dependency_graph(raw):
    data = tomllib.loads(raw.decode())
    (root,) = (pkg for pkg in data["package"] if pkg["name"] == "crapy" and "source" not in pkg)
    del root["version"]
    return data


def check_manifests(report, load):
    names = set()
    archives = set()
    revisions = set()
    relevant = []
    sources = {path: load(path) for path in MANIFESTS + AUDITS}
    check(report["history"] == {path: sha(raw) for path, raw in sources.items()}, "History hashes")
    for path in MANIFESTS:
        for row in tsv(sources[path]):
            if "/" in row["project"]:
                names.add(row["project"].casefold())
            archives.add(row["sha256"])
            revisions.add(row["version"].casefold())
            if row["language"] in LANGUAGES:
                relevant.append(row["sha256"])
    check(len(relevant) == len(set(relevant)) == report["prior_archives"] == 144, "Prior archive total")
    return sources, names, archives, revisions


def audit_history(sources, names):
    audit_bodies = defaultdict(set)
    for path in AUDITS:
        for case in json.loads(sources[path])["cases"]:
            name = case["project"] if "project" in case else "/".join(case["task"].split("__")[1:3])
            names.add(name.casefold())
            if case["body"]:
                audit_bodies[case["language"]].add(case["body"])
    return audit_bodies


def check_identities(report, names):
    identity = report["identities"]
    check(set(identity) == names and len(names) == 549, "Historical identity coverage")
    check(sha(json.dumps(identity, sort_keys=True, indent=2).encode())
          == report["identities_sha256"] == IDENTITY_PIN, "Historical identity digest")
    ids = {item["databaseId"] for item in identity.values()}
    check(len(ids) == 549, "Historical identity IDs")
    for item in identity.values():
        names.add(item["nameWithOwner"].casefold())
        if item["parent"]:
            names.add(item["parent"]["nameWithOwner"].casefold())
            ids.add(item["parent"]["databaseId"])
    return ids


def check_prior_index(prior, audit_bodies):
    check(set(prior) == LANGUAGES, "Prior language coverage")
    for lang, index in prior.items():
        check(index["count"] >= len(audit_bodies[lang])
              and re.fullmatch(r"[a-f0-9]{64}", index["sha256"]), "Prior index summary")


def check_provenance(project, row, expected, exclusions):
    ids, names, archives, revisions = exclusions
    lang, name, revision, root, _, _ = expected
    meta = project["provenance"]
    repo = meta["repository"]
    archive = meta["sha256"]
    check(meta["language"] == lang and repo["full_name"].casefold() == name
          and meta["commit"]["sha"] == revision and project["root"] == root, "Candidate provenance")
    independent = not repo["fork"] and repo["source_id"] is None and repo["parent_id"] is None
    check(independent and repo["id"] not in ids and name not in names, "Repository overlap")
    check(archive not in archives and revision not in revisions, "Archive or revision overlap")
    ids.add(repo["id"])
    names.add(name)
    archives.add(archive)
    revisions.add(revision)
    check(row == dict(language=lang, project=repo["full_name"], version=revision, roots=root,
                      url=f"https://api.github.com/repos/{repo['full_name']}/tarball/{revision}",
                      sha256=archive), "Pilot TSV provenance")


def check_files(project, expected):
    _, _, _, _, count, file_hash = expected
    files = project["files"]
    paths = [file[0] for file in files]
    check(len(files) == len(set(paths)) == count and paths == sorted(paths), "Frozen eligible paths")
    pairs = [file[:2] for file in files]
    check(sha(json.dumps(pairs, separators=(",", ":")).encode())
          == file_hash == project["eligible_sha256"], "Frozen eligible digest")


def file_bodies(files, totals):
    for _, _, status, adaptations, rows in files:
        check(status in {"parsed", "utf8", "parser"}, "File status")
        check(status == "parsed" or not (rows or adaptations), "Rejected file rows")
        totals[status] += 1
        totals["adapted"] += bool(adaptations)
        check(rows == sorted(rows), "Function order")
        check(len(rows) == len(set(map(tuple, rows))), "Duplicate function row")
        for start, end, body, lines in rows:
            check(0 < start <= end and lines >= 0, "Function range")
            check(body is None or re.fullmatch(r"[a-f0-9]{64}", body), "Body fingerprint")
            yield body, lines


def replay_project(project, lang, audit_bodies, seen, language_novel):
    files = project["files"]
    matches = project["matched_prior"]
    prior_set = set(matches)
    check(matches == sorted(prior_set), "Duplicate prior matches")
    used = set()
    totals = Counter(eligible=len(files))
    for body, lines in file_bodies(files, totals):
        if not body or not lines:
            totals["unfingerprinted"] += 1
        elif body in prior_set:
            used.add(body)
            totals["prior"] += 1
        else:
            check(body not in audit_bodies[lang], "Omitted audit overlap")
            if body in seen[lang]:
                totals["repeat"] += 1
            else:
                totals["novel"] += 1
                seen[lang].add(body)
                language_novel[lang].add(body)
    check(used == prior_set, "Unused prior match")
    check(dict(totals) == project["totals"] and totals["novel"] > 0, "Project decision totals")
    return used


def replay(report, load=read):
    check(report["seed"] == 437, "Seed")
    lock = load("calibration/study/Cargo.lock")
    check(sha(lock) == report["study_lock_sha256"]
          and dependency_graph(lock) == dependency_graph(load("Cargo.lock")), "Study lock")
    sources, names, archives, revisions = check_manifests(report, load)
    audit_bodies = audit_history(sources, names)
    ids = check_identities(report, names)
    exclusions = ids, names, archives, revisions
    prior = report["prior_index"]
    check_prior_index(prior, audit_bodies)
    projects = report["projects"]
    manifest = tsv(load("calibration/pilot.tsv"))
    check(len(projects) == len(manifest) == len(EXPECTED), "Five projects required")
    seen = defaultdict(set)
    language_matches = defaultdict(set)
    language_novel = defaultdict(set)
    for project, row, expected in zip(projects, manifest, EXPECTED, strict=True):
        lang = expected[0]
        check_provenance(project, row, expected, exclusions)
        check_files(project, expected)
        used = replay_project(project, lang, audit_bodies, seen, language_novel)
        language_matches[lang].update(used)
    for lang in LANGUAGES:
        check(not language_matches[lang] & language_novel[lang]
              and len(language_matches[lang] | audit_bodies[lang]) <= prior[lang]["count"],
              "Inconsistent historical matches")


class PilotLock(unittest.TestCase):
    def setUp(self):
        self.raw = read(REPORT)
        self.report = json.loads(self.raw)

    def test_locked_protocol(self):
        self.assertEqual(
            sha(read("research/pilot-inputs.md")),
            "bea71fd8c967b79dfefa7317843f7837ea48b7ef791a5648d53bea05862794ce",
        )

    def test_locked_inputs(self):
        replay(self.report)
        verify_pin(self.raw)

    def test_missing_records(self):
        with self.assertRaisesRegex(ValueError, "Five projects"):
            self.report["projects"].pop()
            replay(self.report)

        def missing(path):
            if path == AUDITS[1]:
                raise FileNotFoundError(path)
            return read(path)

        with self.assertRaises(FileNotFoundError):
            replay(json.loads(self.raw), missing)

    def test_wrong_totals(self):
        self.report["projects"][0]["totals"]["novel"] += 1
        with self.assertRaisesRegex(ValueError, "Project decision totals"):
            replay(self.report)

    def test_duplicate_rows_and_repository_overlap(self):
        project = self.report["projects"][0]
        project["files"].append(copy.deepcopy(project["files"][0]))
        with self.assertRaisesRegex(ValueError, "Frozen eligible paths"):
            replay(self.report)
        project["files"].pop()
        rows = next(file[4] for file in project["files"] if file[4])
        rows.insert(0, rows[0])
        with self.assertRaisesRegex(ValueError, "Duplicate function row"):
            replay(self.report)
        rows.pop(0)
        project["provenance"]["repository"]["id"] = next(iter(self.report["identities"].values()))["databaseId"]
        with self.assertRaisesRegex(ValueError, "Repository overlap"):
            replay(self.report)

    def test_inconsistent_prior_match_with_balanced_totals(self):
        first, second = self.report["projects"][:2]
        (shared,) = set(first["matched_prior"]) & set(second["matched_prior"])
        second["matched_prior"].remove(shared)
        second["totals"]["prior"] -= 1
        second["totals"]["novel"] += 1
        with self.assertRaisesRegex(ValueError, "Inconsistent historical matches"):
            replay(self.report)

    def test_tampered_provenance(self):
        verify_pin(self.raw)
        tree = self.report["projects"][0]["provenance"]["commit"]["tree"].encode()
        self.assertEqual(self.raw.count(tree), 1)
        changed = self.raw.replace(tree, b"0" * len(tree))
        with self.assertRaisesRegex(ValueError, "Pilot record digest mismatch"):
            verify_pin(changed)


if __name__ == "__main__":
    unittest.main()

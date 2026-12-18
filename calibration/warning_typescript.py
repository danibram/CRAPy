"""Replicate the selected TypeScript rule without Angular-style spec files."""

import argparse
import csv
import json
import random
import re

import warning_followup as follow
import warning_study as initial
from ballot import packet_contents
from corpus import BASE, Engine, sha
from language_profiles import save
from review_pairs import key_digest

NAME = "typescript"
SEED = 440
SOURCES = BASE / "calibration/warning-typescript.tsv"
PROTOCOL = BASE / "research/warning-typescript.json"
OUTPUT = BASE / "research/warning-final.json"
PROFILE = BASE / "profiles/advisory-v2/length.toml"
TEST = re.compile(r"(?:^|[./_-])(?:tests?|specs?)(?:[./_-]|$)", re.IGNORECASE)


def sources():
    with SOURCES.open() as stream:
        rows = list(csv.DictReader(stream, delimiter="\t"))
    prior = {
        x["project"].lower()
        for x in initial.sources()
        + follow.sources()
        + initial.manifest()
        + initial.ai_strict.sources()
    }
    cases = json.loads(initial.OBSERVATIONS.read_text())["cases"]
    prior.update(s["project"].lower() for s in initial.projects(cases) + cases)
    names = {r["project"].lower() for r in rows}
    if (
        len(rows) != 4
        or len(names) != 4
        or names & prior
        or any(r["language"] != NAME for r in rows)
    ):
        raise ValueError("Expected four new TypeScript projects")
    return rows


def freeze(keys, prepare=False):
    rng = random.Random(SEED)
    seen = initial.prior_bodies()
    for key in keys.values():
        seen.update(c["body"] for c in key["cases"].values())
    sample = []
    populations = {}
    with Engine() as engine:
        if engine.header != json.loads(initial.OBSERVATIONS.read_text())["header"]:
            raise ValueError("Unexpected analyzer")
        for spec in sources():
            count, warnings, controls = initial.candidates(spec, engine, seen)
            warnings = [r for r in warnings if not TEST.search(r["path"])]
            controls = [r for r in controls if not TEST.search(r["path"])]
            sample.extend(rng.sample(warnings, 12) + rng.sample(controls, 3))
            populations[spec["project"]] = {"pool": count, "warnings": len(warnings)}
    rng.shuffle(sample)
    tasks, key = packet_contents(sample)
    rule = json.loads(follow.OUTPUT.read_text())["languages"][NAME]["selected"]
    record = {
        "inputs": {
            p.name: sha(p) for p in (SOURCES, follow.OUTPUT, initial.VOTES[follow.NAME])
        },
        "seed": SEED,
        "exclude": TEST.pattern,
        "reviewers": initial.reviewers(NAME),
        "reviewer_type": "ai",
        "rule": rule,
        "adoption": json.loads(initial.PROTOCOL.read_text())["adoption"],
        "selection": "No refit. Apply the same adoption criteria to the fixed TypeScript rule once. Sample 12 warnings and 3 controls per project.",
        "samples": {
            NAME: {
                "study": key["study"],
                "key_sha256": key_digest(key),
                "tasks": len(tasks),
            }
        },
        "populations": populations,
    }
    save(PROTOCOL, record, not prepare or PROTOCOL.exists())
    if prepare:
        initial.write_packets({NAME: (tasks, key)})
    return key


def previous():
    return {
        **{s: initial.frozen_key(s) for s in initial.SPLITS},
        follow.NAME: initial.frozen_key(follow.NAME, follow.PROTOCOL),
    }


def run(collect=False):
    keys = previous() if collect else follow.run()
    key = initial.frozen_key(NAME, PROTOCOL) if collect else freeze(keys)
    rule = json.loads(PROTOCOL.read_text())["rule"]
    summary, rows = initial.decisions(key, NAME, collect)
    prior = json.loads(follow.OUTPUT.read_text())
    languages = prior["languages"]
    if rule != languages[NAME]["selected"]:
        raise ValueError("TypeScript rule changed before replication")
    languages[NAME] = {**initial.evaluate(rows[NAME], rule), "split": NAME}
    text = initial.profile(languages)
    if collect:
        PROFILE.parent.mkdir(exist_ok=True, parents=True)
        PROFILE.write_text(text)
    if text != PROFILE.read_text():
        raise ValueError("Warning profile differs from replicated selection")
    specs = initial.sources() + follow.sources() + sources()
    ts_projects = [s for s in specs if s["language"] == NAME]
    report = {
        "typescript_panel": summary,
        "protocol_sha256": sha(PROTOCOL),
        "profile_sha256": sha(PROFILE),
        "languages": languages,
        "workload": {**prior["workload"], **follow.workload(languages, ts_projects)},
    }
    save(OUTPUT, report, not collect)
    initial.verify_cli({**keys, NAME: key}, specs, PROFILE)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--prepare", action="store_true")
    mode.add_argument("--collect", action="store_true")
    mode.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if args.prepare:
        freeze(previous(), True)
    else:
        run(args.collect)

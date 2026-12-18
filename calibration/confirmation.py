"""Freeze an independent function sample and evaluate review rules without refitting."""

import argparse
import csv
import json
import random
from collections import Counter, defaultdict
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

import numpy as np
from ballot import ballot_html, consensus, holdout, packet_contents, write_packet
from corpus import (
    BASE,
    CACHE,
    MANIFEST,
    METRICS,
    Engine,
    manifest,
    measure_project,
    members,
    sha,
    snapshot,
)
from fit import read_project
from language_profiles import LANGUAGES, save
from review import OBSERVATIONS, SEED, outcomes, rates, rules, summarize, uncertainty
from review_cli import check_cli
from review_data import ROOT
from review_pairs import RULES, key_digest

SOURCES = BASE / "calibration/confirmation.tsv"
REPORT = BASE / "research/confirmation.json"
KIT = ROOT / "confirmation"
BATCH_SIZE = 10
BANDS = (5, 15, 40, 110)
PER_STRATUM = 2
TARGETS = {"balanced_accuracy": 0.65, "sensitivity": 0.60, "specificity": 0.60}


def added(case, limits, checks=RULES):
    lang = case["language"]
    if lang not in checks:
        return False
    metric, limit = checks[lang]
    return case[metric] > limit and not (np.asarray(case["counts"]) > limits).any()


def sample_project(pool, rng, limits, checks=RULES):
    bands = defaultdict(list)
    for case in pool:
        lines = case["counts"][METRICS.index("code_lines")]
        for top in BANDS:
            if lines <= top:
                bands[top].append(case)
                break
    selected = []
    for top in BANDS:
        band = bands[top]
        if len(band) < PER_STRATUM:
            raise ValueError("Empty or sparse length band")
        for flag in (False, True):
            group = [c for c in band if added(c, limits, checks) == flag]
            for case in rng.sample(group, min(PER_STRATUM, len(group))):
                selected.append(
                    {
                        **case,
                        "band": top,
                        "additional": flag,
                        "share": len(group) / len(band),
                    }
                )
    return selected


def projects(archive):
    previous = {s["project"].lower() for s in manifest()}
    previous.update(c["project"] for c in archive)
    with SOURCES.open() as stream:
        specs = list(csv.DictReader(stream, delimiter="\t"))
    if Counter(s["language"] for s in specs) != dict.fromkeys(LANGUAGES, 6):
        raise ValueError("Expected six independent projects per language")
    for spec in specs:
        project = spec["project"].lower()
        if project in previous:
            raise ValueError(f"Repeated project {project}")
        previous.add(project)
    return specs


def draw():
    data = json.loads(OBSERVATIONS.read_text())
    seen = defaultdict(set)
    for case in data["cases"]:
        seen[case["language"]].add(case["body"])
    for spec in manifest():
        if spec["language"] in LANGUAGES:
            cached = CACHE / "rows" / (spec["sha256"] + ".json")
            measured = read_project(spec) if cached.exists() else measure_project(spec)
            for row in measured["rows"]:
                seen[spec["language"]].add(row[2])
    sample = []
    rng = random.Random(SEED)
    with Engine(experimental=True) as engine:
        if data["header"] != engine.header:
            raise ValueError("Analyzer mismatch")
        for spec in projects(data["cases"]):
            lang = spec["language"]
            metric = RULES[lang][0] if lang in RULES else None
            pool = holdout(
                spec, engine, seen[lang], metric=metric, published_sample=False
            )
            try:
                sample.extend(
                    sample_project(pool, rng, rules(engine.header["policy"])[0])
                )
            except ValueError as exc:
                raise ValueError(f"Insufficient sample in {spec['project']}") from exc
    rng.shuffle(sample)
    return sample


def replay(sample, specs=None, checks=RULES, config=None, *, warn_config=None):
    data = json.loads(OBSERVATIONS.read_text())
    pending = defaultdict(list)
    for case in sample:
        pending[case["project"], case["path"]].append(case)
    for spec in specs if specs is not None else projects(data["cases"]):
        project = spec["project"].lower()
        if not any(p == project for p, _ in pending):
            continue
        for path, _, read in members(snapshot(spec)):
            cases = pending.pop((project, path), None)
            if cases:
                source = read()
                check_cli(
                    path,
                    source,
                    cases,
                    data["header"]["policy"],
                    checks,
                    warn_config=warn_config,
                )
                if config:
                    check_cli(
                        path, source, cases, data["header"]["policy"], checks, config
                    )
    if pending:
        raise ValueError(f"Missing source files for CLI replay: {list(pending)}")
    print(f"CLI verified {len(sample)} blind review cases")


def freeze(key):
    if any(len(c["counts"]) != len(METRICS) for c in key["cases"].values()):
        raise ValueError("Invalid metric count")
    return {
        "inputs": {
            p.name: sha(p)
            for p in (MANIFEST, SOURCES, OBSERVATIONS, BASE / "Cargo.lock")
        },
        "study": key["study"],
        "key_sha256": key_digest(key),
        "seed": SEED,
        "max_lines": list(BANDS),
        "per_stratum": PER_STRATUM,
        "additional_checks": {k: list(v) for k, v in RULES.items()},
        "targets": TARGETS,
        "cases": dict(Counter(c["language"] for c in key["cases"].values())),
    }


def meets(counts):
    return all(counts[k] >= target for k, target in TARGETS.items())


def stratum(case):
    return case["project"], case["band"], case["additional"]


def weights(cases):
    count = Counter(map(stratum, cases))
    return np.array([c["share"] / count[stratum(c)] for c in cases])


def weighted_summary(y, flag, weight):
    totals = weight @ outcomes(y, flag)
    tp, fn, fp, tn = totals
    return {
        "raw": summarize(y, flag),
        "sensitivity": float(tp / (tp + fn)),
        "specificity": float(tn / (tn + fp)),
        "balanced_accuracy": float(rates(totals)),
    }


def fixed_comparison(cases, lang, policy, checks=RULES):
    projects = np.array([c["project"] for c in cases])
    y = np.array([c["assessment"] == "review" for c in cases], dtype=bool)
    if min(len(set(projects[y])), len(set(projects[~y]))) < 2:
        return {"status": "insufficient_projects"}
    base = (np.array([c["counts"] for c in cases]) > rules(policy)[0]).any(axis=1)
    weight = weights(cases)
    original = weighted_summary(y, base, weight)
    report = {"default": original, "default_meets_targets": meets(original)}
    if lang not in checks:
        return {
            **report,
            "status": "default_meets_targets" if meets(original) else "below_target",
        }
    metric, limit = checks[lang]
    proposed = base | np.array([c[metric] > limit for c in cases])
    candidate = weighted_summary(y, proposed, weight)
    interval = uncertainty(projects, y, base, proposed, sample_weight=weight)
    omitted = {}
    for p in sorted(set(projects)):
        keep = projects != p
        a = weighted_summary(y[keep], base[keep], weight[keep])
        b = weighted_summary(y[keep], proposed[keep], weight[keep])
        omitted[p] = round(b["balanced_accuracy"] - a["balanced_accuracy"], 5)
    improvement = (
        interval["delta_balanced_accuracy_95"][0] > 0 and min(omitted.values()) > 0
    )
    return {
        **report,
        "candidate": candidate,
        **interval,
        "delta_without_each_project": omitted,
        "status": "candidate_meets_targets"
        if improvement and meets(candidate)
        else "default_meets_targets"
        if meets(original)
        else "below_target",
    }


def batches(cases):
    for language in LANGUAGES:
        ids = [i for i, c in cases.items() if c["language"] == language]
        for start in range(0, len(ids), BATCH_SIZE):
            name = f"{language}-{start // BATCH_SIZE + 1:02}"
            yield name, ids[start : start + BATCH_SIZE]


def write_batches(path, tasks, key):
    by_id = {task["id"]: task for task in tasks}
    with ZipFile(path, "w", compression=ZIP_DEFLATED) as archive:
        for name, ids in batches(key["cases"]):
            html = ballot_html(key["study"], [by_id[i] for i in ids], name)
            archive.writestr(name + ".html", html)


def evaluate(key, ballots, policy):
    summary, agreed = consensus(key, ballots)
    coverage = Counter(vote["id"] for ballot in ballots for vote in ballot["votes"])
    reports = {}
    for lang in LANGUAGES:
        tasks = {i: c for i, c in key["cases"].items() if c["language"] == lang}
        remaining = sum(coverage[item] < 2 for item in tasks)
        cases = [c for c in agreed if c["language"] == lang]
        report = {
            "tasks": len(tasks),
            "awaiting_votes": remaining,
            "agreed": len(cases),
        }
        if not tasks or remaining:
            report["status"] = "awaiting_votes"
        elif set(map(stratum, cases)) != set(map(stratum, tasks.values())):
            report["status"] = "insufficient_consensus"
        else:
            report.update(fixed_comparison(cases, lang, policy))
        reports[lang] = report
    missing = {
        name: sum(max(0, 2 - coverage[i]) for i in ids)
        for name, ids in batches(key["cases"])
    }
    return {
        **summary,
        "study": key["study"],
        "languages": reports,
        "missing_votes_by_batch": {k: v for k, v in missing.items() if v},
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--prepare", action="store_true")
    mode.add_argument("--check", action="store_true")
    mode.add_argument(
        "--directory", type=Path, help="Read this study's exports from one directory"
    )
    mode.add_argument("--votes", type=Path, nargs="+")
    args = parser.parse_args()
    if args.votes or args.directory:
        key = json.loads((KIT / "key.json").read_text())
        save(REPORT, freeze(key), True)
        files = args.votes
        if args.directory:
            if not args.directory.is_dir():
                parser.error("Expected an existing directory")
            files = sorted(args.directory.glob(f"crapy-{key['study'][:8]}-*.json"))
        ballots = [json.loads(path.read_text()) for path in files]
        policy = json.loads(OBSERVATIONS.read_text())["header"]["policy"]
        print(json.dumps(evaluate(key, ballots, policy), indent=2, allow_nan=False))
    else:
        sample = draw()
        tasks, key = packet_contents(sample)
        save(REPORT, freeze(key), args.check or REPORT.exists())
        if args.check:
            replay(sample)
        if args.prepare:
            write_packet(KIT, sample)
            write_batches(KIT / "batches.zip", tasks, key)
            print(KIT / "index.html")
            print(KIT / "batches.zip")

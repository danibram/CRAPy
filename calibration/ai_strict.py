"""Audit five languages on new projects with blind AI consensus only."""

import argparse
import csv
import json
import random
from collections import Counter, defaultdict
from pathlib import Path

from ai_review import comparison, original_key, panel
from ballot import holdout, packet_contents
from confirmation import (
    BANDS,
    TARGETS,
    added,
    fixed_comparison,
    projects,
    replay,
    write_batches,
)
from corpus import BASE, MANIFEST, METRICS, Engine, manifest, sha, study_lock
from language_profiles import LANGUAGES, save
from parser_quality import measure
from review import OBSERVATIONS, SEED, rules
from review_data import ROOT
from review_pairs import key_digest

KIT = ROOT / "strict"
SOURCES = BASE / "calibration/ai-strict.tsv"
PROTOCOL = BASE / "research/ai-strict-sample.json"
OUTPUT = BASE / "research/ai-strict.json"
VOTES = BASE / "calibration/ai-strict-votes.jsonl"
N = 5
ROLES = ("a", "b", "c")
CHECKS = {lang: ("code_lines", 40) for lang in LANGUAGES}
PROFILE = BASE / "profiles/ai-length-v1/js-ts.toml"
WARNING_PROFILE = BASE / "profiles/advisory-v1/length.toml"


def sources():
    data = json.loads(OBSERVATIONS.read_text())
    previous = {s["project"].lower() for s in manifest() + projects(data["cases"])}
    previous.update(c["project"] for c in data["cases"])
    with SOURCES.open() as stream:
        specs = list(csv.DictReader(stream, delimiter="\t"))
    if Counter(s["language"] for s in specs) != dict.fromkeys(LANGUAGES, 6):
        raise ValueError("Expected six new projects per language")
    for spec in specs:
        name = spec["project"].lower()
        if name in previous:
            raise ValueError(f"Repeated project {name}")
        previous.add(name)
    return specs


def draw():
    data = json.loads(OBSERVATIONS.read_text())
    seen = {c["body"] for c in data["cases"]}
    seen.update(c["body"] for c in original_key()["cases"].values())
    rng = random.Random(SEED)
    sample = []
    with Engine() as engine:
        if data["header"] != engine.header:
            raise ValueError("Analyzer mismatch")
        for spec in sources():
            pool = holdout(
                spec,
                engine,
                seen,
                published_sample=False,
                exclude_adaptations=("rust_macro_spacing",),
            )
            bands = defaultdict(list)
            for case in pool:
                lines = case["counts"][METRICS.index("code_lines")]
                for top in BANDS:
                    if lines <= top:
                        bands[top].append(
                            {
                                **case,
                                "code_lines": lines,
                                "band": top,
                                "share": 1.0,
                                "additional": False,
                            }
                        )
                        break
            for top in BANDS:
                if len(bands[top]) < N:
                    raise ValueError(
                        f"Small group {spec['project']} {top} {len(bands[top])}"
                    )
                sample.extend(rng.sample(bands[top], N))
    rng.shuffle(sample)
    return packet_contents(sample)


def freeze(key):
    return {
        "study": key["study"],
        "key_sha256": key_digest(key),
        "inputs": {
            p.name: sha(p)
            for p in (SOURCES, MANIFEST, OBSERVATIONS, PROFILE, study_lock())
        },
        "reviewer_type": "ai",
        "roles_per_language": ROLES,
        "seed": SEED,
        "max_lines": BANDS,
        "per_band": N,
        "cases": dict(Counter(c["language"] for c in key["cases"].values())),
        "checks": CHECKS,
        "targets": TARGETS,
        "consensus": "at least two matching decisions and no opposing decision",
    }


def prepare():
    tasks, key = draw()
    save(PROTOCOL, freeze(key), PROTOCOL.exists())
    KIT.mkdir(exist_ok=True, parents=True)
    (KIT / "key.json").write_text(json.dumps(key, indent=2) + "\n")
    write_batches(KIT / "batches.zip", tasks, key)


def choose(result):
    if result.get("default_meets_targets"):
        return "default"
    if result["status"] == "candidate_meets_targets":
        return "candidate"
    return None


def assess(key, forms, policy, lang):
    tasks = {i: c for i, c in key["cases"].items() if c["language"] == lang}
    reviewers = [f"ai-{lang}-{role}" for role in ROLES]
    summary, votes, strict, _ = panel({**key, "cases": tasks}, forms, reviewers)
    result = comparison(tasks, strict, lang, policy, CHECKS)
    omitted = {}
    if "default" in result:
        for project in sorted({c["project"] for c in strict}):
            rest = [c for c in strict if c["project"] != project]
            baseline = fixed_comparison(rest, lang, policy, checks={})
            omitted[project] = baseline.get("default")
    return {
        **summary,
        "reviewers": {
            r: dict(Counter(v[r] for v in votes.values())) for r in reviewers
        },
        "strict": result,
        "default_without_each_project": omitted,
        "selected": choose(result),
    }


def verify_cli(key):
    limits = rules(json.loads(OBSERVATIONS.read_text())["header"]["policy"])[0]
    cases = [
        {**c, "additional": added(c, limits, CHECKS)} for c in key["cases"].values()
    ]
    replay(cases, sources(), CHECKS, PROFILE, warn_config=WARNING_PROFILE)


def study(key, forms):
    save(PROTOCOL, freeze(key), True)
    policy = json.loads(OBSERVATIONS.read_text())["header"]["policy"]
    groups = defaultdict(list)
    for form in forms:
        lang = form["batch"].split("-")[0]
        if lang not in LANGUAGES:
            raise ValueError("Unexpected language")
        groups[lang].append(form)
    results = {lang: assess(key, groups[lang], policy, lang) for lang in LANGUAGES}
    coverage = measure(sources())
    return {
        "study": key["study"],
        "reviewer_type": "ai",
        "human_votes": 0,
        "submissions": sum(len(f["votes"]) for f in forms),
        "forms": len(forms),
        "languages": results,
        "coverage": coverage,
        "passes": all(
            results[lang]["selected"] and coverage[lang]["passes"] for lang in LANGUAGES
        ),
    }


def run(directory):
    if directory:
        key = json.loads((KIT / "key.json").read_text())
        forms = [
            json.loads(path.read_text()) for path in sorted(directory.glob("*/*.json"))
        ]
    else:
        _, key = draw()
        forms = [json.loads(line) for line in VOTES.read_text().splitlines()]
    result = study(key, forms)
    verify_cli(key)
    if directory:
        with VOTES.open("x") as archive:
            for form in forms:
                print(
                    json.dumps(form, sort_keys=True, separators=(",", ":")),
                    file=archive,
                )
    result["inputs"] = {p.name: sha(p) for p in (PROTOCOL, VOTES)}
    save(OUTPUT, result, not directory)
    if not result["passes"]:
        raise SystemExit("Strict AI validation below target")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--prepare", action="store_true")
    mode.add_argument("--collect", type=Path)
    mode.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if args.prepare:
        prepare()
    else:
        run(args.collect)

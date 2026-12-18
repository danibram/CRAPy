"""Measure the extra flags on reserved projects and prepare matched blind reviews."""

import argparse
import hashlib
import json
import random
from collections import Counter, defaultdict
from pathlib import Path

from ballot import KEY, holdout, read_votes, render, write_packet
from corpus import BASE, MANIFEST, METRICS, Engine, manifest, sha
from language_profiles import save, training_bodies
from review import OBSERVATIONS, SEED
from review_data import ROOT
from review_signals import RESULT

RULES = {
    "typescript": ("local_dependency_edges", 4),
    "python": ("simple_statements", 14),
}
PAIRS = 3
KIT = ROOT / "pairs"
REPORT = BASE / "research/review-pairs.json"


def key_digest(key):
    return hashlib.sha256(json.dumps(key, sort_keys=True).encode()).hexdigest()


def sample_project(pool, policy, metric, limit, rng):
    eligible = [
        c
        for c in pool
        if all(v <= policy[k] for k, v in zip(METRICS, c["counts"], strict=True))
    ]
    flagged = [c for c in eligible if c[metric] > limit]
    controls = [c for c in eligible if c[metric] <= limit]
    rng.shuffle(flagged)
    rng.shuffle(controls)
    result = []
    line = METRICS.index("code_lines")
    for case in flagged:
        if not controls or len(result) == PAIRS * 2:
            break
        size = case["counts"][line]
        control = min(controls, key=lambda x: abs(x["counts"][line] - size))
        if abs(control["counts"][line] - size) > 2:
            continue
        controls.remove(control)
        pair = len(result) // 2
        result.extend(
            [
                {**case, "pair": pair, "flag": True},
                {**control, "pair": pair, "flag": False},
            ]
        )
    return result, {
        "functions": len(pool),
        "default_flags": len(pool) - len(eligible),
        "additional_flags": len(flagged),
        "sampled_pairs": len(result) // 2,
    }


def prepare():
    data = json.loads(OBSERVATIONS.read_text())
    signals = json.loads(RESULT.read_text())
    if signals["inputs"][OBSERVATIONS.name] != sha(OBSERVATIONS):
        raise ValueError("Rebuild signal comparison")
    for lang, (metric, limit) in RULES.items():
        fitted = signals["languages"][lang]["one_extra_trigger"]
        if set(fitted["fold_choices"]) != {f"{metric}>{limit}"}:
            raise ValueError("Candidate differs across folds")
    original = json.loads(KEY.read_text())
    if original["observations"] != sha(OBSERVATIONS):
        raise ValueError("Rebuild first ballot")
    previous = {c["project"] for c in data["cases"]}
    seen = training_bodies()
    for c in [*data["cases"], *original["cases"].values()]:
        seen[c["language"]].add(c["body"])
    rng = random.Random(SEED)
    sample = []
    stats = {}
    excluded = []
    with Engine(experimental=True) as engine:
        if data["header"] != engine.header:
            raise ValueError("Analyzer mismatch")
        for spec in manifest():
            lang, project = spec["language"], spec["project"].lower()
            if spec["split"] != "holdout" or lang not in RULES:
                continue
            if project in previous:
                excluded.append(project)
                continue
            metric, limit = RULES[lang]
            pool = holdout(spec, engine, seen[lang], metric=metric)
            chosen, counts = sample_project(
                pool, engine.header["policy"], metric, limit, rng
            )
            if counts["sampled_pairs"] != PAIRS:
                raise ValueError(f"Too few matched functions in {project}")
            stats[project] = {"language": lang, **counts}
            sample.extend(chosen)
    rng.shuffle(sample)
    _, key = render(sample)
    return sample, {
        "inputs": {p.name: sha(p) for p in (OBSERVATIONS, MANIFEST, RESULT)},
        "excluded_projects": excluded,
        "original_study": original["study"],
        "study": key["study"],
        "key_sha256": key_digest(key),
        "rules": RULES,
        "seed": SEED,
        "projects": stats,
    }


def paired_results(key, agreed):
    decisions = {c["item"]: c["assessment"] for c in agreed}
    pairs = defaultdict(dict)
    for item, case in key["cases"].items():
        group = (case["language"], case["project"], case["pair"])
        sides = pairs[group]
        if case["flag"] in sides:
            raise ValueError("Repeated side of a pair")
        sides[case["flag"]] = decisions.get(item)
    counts = defaultdict(Counter)
    for (lang, _, _), sides in pairs.items():
        if set(sides) != {False, True}:
            raise ValueError("Missing side of a pair")
        if None in sides.values():
            outcome = "incomplete"
        elif sides[True] == sides[False]:
            outcome = "both_" + sides[True]
        else:
            outcome = (
                "flagged_only_review"
                if sides[True] == "review"
                else "control_only_review"
            )
        counts[lang][outcome] += 1
    return dict(counts)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--prepare", action="store_true")
    mode.add_argument("--check", action="store_true")
    mode.add_argument("--votes", type=Path, nargs="+")
    args = parser.parse_args()
    if args.votes:
        key, summary, agreed = read_votes(KIT / "key.json", args.votes)
        if key_digest(key) != json.loads(REPORT.read_text())["key_sha256"]:
            raise ValueError("Wrong matched ballot")
        print(
            json.dumps(
                {
                    **summary,
                    "study": key["study"],
                    "pairs": paired_results(key, agreed),
                },
                indent=2,
            )
        )
    else:
        sample, report = prepare()
        save(REPORT, report, args.check)
        if args.prepare:
            write_packet(KIT, sample)
            print(KIT / "index.html")

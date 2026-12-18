"""Test additional review triggers and compare requests with matched approvals."""

import argparse
import json
from collections import Counter, defaultdict

import numpy as np
from check_v3 import losses
from corpus import BASE, MANIFEST, Engine, manifest, sha, study_lock
from language_profiles import LANGUAGES, PROFILE, save
from review import DRAWS, OBSERVATIONS, SEED, choose, rules, summarize, uncertainty
from review_data import (
    REQUESTS,
    candidates,
    enclosing,
    read_lock,
    source_path,
    source_url,
    sources,
)
from scales_v3 import EXTRA, OUTPUT, V2

MEASUREMENTS = BASE / "research/review-signals.json"
RESULT = BASE / "research/review-signal-results.json"


def measure(data):
    archive = candidates()
    locked, labels = read_lock(archive)
    by_id = {row["comment"]: row for row in archive}
    rows = [by_id[case["comment"]] for case in data["cases"]]
    sources(rows, locked)
    reviewers = {}
    measurements = []
    with Engine(experimental=True) as engine:
        if data["header"] != engine.header:
            raise ValueError("Analyzer mismatch")
        for case, raw in zip(data["cases"], rows, strict=True):
            code = source_path(source_url(raw)).read_bytes().decode()
            result = engine.scan(raw["path"], code)
            match = enclosing(result["rows"], case["line"])
            if (
                raw["review"] != case["review"]
                or labels[case["comment"]] != case["assessment"]
                or not match
                or match[:-1]
                != [case["start"], case["end"], case["body"], *case["counts"]]
            ):
                raise ValueError("Different function or assessment")
            reviewer = reviewers.setdefault(raw["reviewer"], len(reviewers))
            measurements.append(
                [case["comment"], reviewer, *[match[-1][k] for k in EXTRA]]
            )
    return {
        "observations_sha256": sha(OBSERVATIONS),
        "columns": ["comment", "reviewer_group", *EXTRA],
        "rows": measurements,
    }


def matched(keys, y, scores):
    groups = defaultdict(list)
    for i, key in enumerate(keys):
        groups[key].append(i)
    total = pairs = 0
    values = []
    for indices in groups.values():
        idx = np.array(indices)
        positive = idx[y[idx]]
        negative = idx[~y[idx]]
        if not len(positive) or not len(negative):
            continue
        total += len(indices)
        pairs += len(positive) * len(negative)
        row = {}
        for name, risk in scores.items():
            a = risk[positive, None]
            b = risk[negative]
            row[name] = np.mean((a > b) + 0.5 * (a == b))
        values.append(row)
    return {
        "groups": len(groups),
        "mixed_groups": len(values),
        "functions_in_mixed_groups": total,
        "pairs": pairs,
        "macro_concordance": {
            name: round(float(np.mean([v[name] for v in values])), 5) for name in scores
        }
        if values
        else None,
    }


def folds(projects, reviewers):
    for project in sorted(set(projects)):
        test = projects == project
        train = ~test & ~np.isin(reviewers, reviewers[test])
        yield train, test


def extensions(default, extra, scales):
    options = {"default": default}
    for metric in EXTRA:
        for factor in (1, 2, 0.5):
            limit = int(scales[metric] * factor)
            options[f"{metric}>{limit}"] = default | (extra[metric] > limit)
    options["local_duplicate_statements>0"] = default | (
        extra["local_duplicate_statements"] > 0
    )
    return options


def compare_flags(cases, projects, y, default, candidate):
    added = Counter(
        c["assessment"]
        for c, hit in zip(cases, candidate & ~default, strict=True)
        if hit
    )
    return {
        **summarize(y, candidate),
        **uncertainty(projects, y, default, candidate),
        "additional_flags": dict(added),
    }


def evaluate(cases, policy, v2, v3, local):
    projects = np.array([c["project"] for c in cases])
    reviewers = np.array([c["reviewer_group"] for c in cases])
    y = np.array([c["assessment"] in REQUESTS for c in cases])
    x = np.array([c["counts"] for c in cases])
    default = (x > rules(policy)[0]).any(axis=1)
    extra = {key: np.array([c[key] for c in cases]) for key in EXTRA}
    options = extensions(default, extra, local["scales"])
    names = list(options)
    predictions = np.column_stack(list(options.values()))

    def fit(keep):
        tuned = np.empty_like(y)
        chosen = Counter()
        purged = 0
        for train, test in folds(projects[keep], reviewers[keep]):
            purged += int(np.any(~test & ~train))
            col = choose(predictions[keep[train]], y[keep[train]])
            tuned[keep[test]] = predictions[keep[test], col]
            chosen[names[col]] += 1
        return {
            **compare_flags(
                [cases[i] for i in keep],
                projects[keep],
                y[keep],
                default[keep],
                tuned[keep],
            ),
            "fold_choices": dict(chosen),
            "folds_with_other_reviewer_cases_removed": purged,
        }

    sizes = Counter(projects.tolist())
    largest = max(sorted(sizes), key=sizes.get)
    training = {s["project"].lower() for s in manifest() if s["split"] == "train"}
    sensitivity = {}
    for label, omit in (
        ("largest", {largest}),
        ("reference_training", training & set(sizes)),
    ):
        if omit:
            keep = np.flatnonzero(~np.isin(projects, sorted(omit)))
            sensitivity[label] = {
                "omitted_projects": sorted(omit),
                "default": summarize(y[keep], default[keep]),
                "one_extra_trigger": fit(keep),
            }

    rows = [[*c["counts"], c] for c in cases]
    risk = losses(rows, v2, v3)
    scores = {
        "default": default,
        "body_lines": risk["body_lines"],
        "v2": risk["v2"],
        "v3": risk["v3"],
        "v3_language": losses(rows, v2, local)["v3"],
    }
    return {
        "functions": len(cases),
        "default": summarize(y, default),
        "duplicate_trigger": compare_flags(
            cases, projects, y, default, options["local_duplicate_statements>0"]
        ),
        "one_extra_trigger": fit(np.arange(len(cases))),
        "sensitivity": sensitivity,
        "all": matched([0] * len(cases), y, scores),
        "within_project": matched(projects, y, scores),
        "within_reviewer": matched(reviewers, y, scores),
        "within_project_and_reviewer": matched(
            zip(projects, reviewers, strict=True), y, scores
        ),
    }


def study(data, measurements):
    if (
        measurements["observations_sha256"] != sha(OBSERVATIONS)
        or measurements["columns"] != ["comment", "reviewer_group", *EXTRA]
        or data["cargo_lock_sha256"] != sha(study_lock())
    ):
        raise ValueError("Rebuild review signals")
    groups = defaultdict(list)
    for case, row in zip(data["cases"], measurements["rows"], strict=True):
        if (
            case["comment"] != row[0]
            or case["language"] not in LANGUAGES
            or case["assessment"] not in REQUESTS | {"approval"}
            or any(type(v) is not int or v < 0 for v in row)
        ):
            raise ValueError("Missing or invalid measurement")
        groups[case["language"]].append(
            {**case, **dict(zip(measurements["columns"], row, strict=True))}
        )
    v2, v3, local = [json.loads(p.read_text()) for p in (V2, OUTPUT, PROFILE)]
    return {
        "inputs": {
            p.name: sha(p)
            for p in (OBSERVATIONS, MEASUREMENTS, V2, OUTPUT, PROFILE, MANIFEST)
        },
        "seed": SEED,
        "draws": DRAWS,
        "languages": {
            lang: evaluate(
                groups[lang], data["header"]["policy"], v2, v3, local["languages"][lang]
            )
            for lang in LANGUAGES
        },
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--replay", action="store_true")
    args = parser.parse_args()
    data = json.loads(OBSERVATIONS.read_text())
    if args.replay:
        save(MEASUREMENTS, measure(data), args.check)
    save(RESULT, study(data, json.loads(MEASUREMENTS.read_text())), args.check)

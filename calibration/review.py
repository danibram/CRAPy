"""Estimate review trade-offs with one held-out repository at a time."""

import argparse
import json
from collections import Counter

import numpy as np
from corpus import BASE, METRICS, sha, study_lock
from language_profiles import LANGUAGES, save
from review_data import LOCK, REQUESTS, REVISION, TABLES, collect

OBSERVATIONS = BASE / "research/review-observations.json"
RESULT = BASE / "research/review-results.json"
SEED = 437
DRAWS = 2000
FACTORS = (1, 1.25, 0.75, 1.5, 0.5, 2, 0.25)
LINES = (60, 40, 30, 20, 15, 10, 5, 0, 90, 120)


def rules(policy):
    base = np.array([policy[k] for k in METRICS], dtype=int)
    return np.floor(np.outer(FACTORS, base)).astype(int)


def single_changes(grid):
    options = [grid[0]]
    for scaled in grid[1:]:
        for idx in np.flatnonzero(scaled != grid[0]):
            changed = grid[0].copy()
            changed[idx] = scaled[idx]
            options.append(changed)
    return np.array(options)


def choose(predicted, y):
    if not y.any() or y.all():
        raise ValueError("Both decisions required in training")
    tp = predicted[y].sum(axis=0)
    fp = predicted[~y].sum(axis=0)
    return int(np.argmax(tp * (~y).sum() - fp * y.sum()))


def outcomes(y, flag):
    return np.array([y & flag, y & ~flag, ~y & flag, ~y & ~flag]).T


def rates(counts):
    tp, fn, fp, tn = counts.T
    return (tp / (tp + fn) + tn / (fp + tn)) / 2


def summarize(y, flag):
    counts = outcomes(y, flag).sum(axis=0)
    tp, fn, fp, tn = map(int, counts)
    return {
        "caught": tp,
        "missed": fn,
        "flagged_approvals": fp,
        "passed_approvals": tn,
        "sensitivity": round(tp / (tp + fn), 5),
        "specificity": round(tn / (tn + fp), 5),
        "balanced_accuracy": round(float(rates(counts)), 5),
    }


def uncertainty(groups, y, base, candidate, *, sample_weight=None):
    unique, index = np.unique(groups, return_inverse=True)
    pairs = np.hstack([outcomes(y, base), outcomes(y, candidate)])
    if sample_weight is not None:
        pairs = pairs * sample_weight[:, None]
    by_project = np.zeros(
        (len(unique), 8), dtype=float if sample_weight is not None else int
    )
    np.add.at(by_project, index, pairs)
    rng = np.random.default_rng(SEED)
    weights = rng.multinomial(
        len(unique), np.full(len(unique), 1 / len(unique)), size=DRAWS
    )
    draws = weights @ by_project
    valid = (draws[:, :2].sum(axis=1) > 0) & (draws[:, 2:4].sum(axis=1) > 0)
    draws = draws[valid]
    delta = rates(draws[:, 4:]) - rates(draws[:, :4])
    return {
        "draws_with_both_outcomes": len(draws),
        "delta_balanced_accuracy_95": np.quantile(delta, [0.025, 0.975])
        .round(5)
        .tolist(),
    }


def evaluate(cases, policy):
    if any(
        c["assessment"] not in REQUESTS | {"approval", "review", "continue"}
        for c in cases
    ):
        raise ValueError("Unresolved decisions cannot train a policy")
    groups = np.array([c["project"] for c in cases])
    y = np.array([c["assessment"] in REQUESTS | {"review"} for c in cases], dtype=bool)
    report = {
        "functions": len(cases),
        "projects": len(set(groups)),
        "assessments": dict(Counter(c["assessment"] for c in cases)),
        "request_projects": len(set(groups[y])),
        "approval_projects": len(set(groups[~y])),
    }
    if min(report["request_projects"], report["approval_projects"]) < 2:
        return {**report, "status": "insufficient_projects"}
    x = np.array([c["counts"] for c in cases])
    limits = rules(policy)
    predicted = (x[:, None, :] > limits).any(axis=2)
    by_lines = x[:, [METRICS.index("code_lines")]] > LINES
    changes = single_changes(limits)
    individual = (x[:, None, :] > changes).any(axis=2)
    single = np.empty_like(y)
    default = predicted[:, 0]
    tuned = np.empty_like(y)
    length = np.empty_like(y)
    chosen = Counter()
    for project in sorted(set(groups)):
        test = groups == project
        scale = choose(predicted[~test], y[~test])
        chosen[str(FACTORS[scale])] += 1
        tuned[test] = predicted[test, scale]
        single[test] = individual[test, choose(individual[~test], y[~test])]
        length[test] = by_lines[test, choose(by_lines[~test], y[~test])]
    selected = choose(predicted, y)
    selected_single = changes[choose(individual, y)]
    caught = Counter(
        c["assessment"] for c, flagged in zip(cases, default, strict=True) if flagged
    )
    return {
        **report,
        "status": "exploratory",
        "default": summarize(y, default),
        "default_flags_by_assessment": dict(caught),
        "one_limit": {
            **summarize(y, single),
            **uncertainty(groups, y, default, single),
            "full_sample_changes": {
                METRICS[i]: int(selected_single[i])
                for i in np.flatnonzero(selected_single != limits[0])
            },
        },
        "fitted_lines": summarize(y, length),
        "scaled_policy": summarize(y, tuned),
        "fold_factors": dict(chosen),
        "full_sample_factor": FACTORS[selected],
        "full_sample_limits": dict(
            zip(METRICS, limits[selected].tolist(), strict=True)
        ),
        **uncertainty(groups, y, default, tuned),
    }


def compare(cases, policy):
    return {
        lang: evaluate([c for c in cases if c["language"] == lang], policy)
        for lang in LANGUAGES
    }


def study(data):
    cases = data["cases"]
    if (
        data["lock_sha256"] != sha(LOCK)
        or data["cargo_lock_sha256"] != sha(study_lock())
        or data["revision"] != REVISION
        or data["tables"] != TABLES
        or len(cases) + sum(data["excluded"].values()) != data["candidates"]
        or len({c["pr"] for c in cases}) != len(cases)
        or len({(c["language"], c["body"]) for c in cases}) != len(cases)
    ):
        raise ValueError("Rebuild review observations")
    policy = data["header"]["policy"]
    largest = {}
    for lang in LANGUAGES:
        sample = [c for c in cases if c["language"] == lang]
        sizes = Counter(c["project"] for c in sample)
        project = max(sorted(sizes), key=sizes.get)
        others = [c for c in sample if c["project"] != project]
        largest[lang] = {
            "omitted_project": project,
            "omitted_count": sizes[project],
            "comparison": evaluate(others, policy),
        }
    return {
        "observations_sha256": sha(OBSERVATIONS),
        "without_largest_project": largest,
        "seed": SEED,
        "draws": DRAWS,
        "factors": FACTORS,
        "line_limits": LINES,
        "default": {k: policy[k] for k in METRICS},
        "languages": compare(cases, policy),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    parser.add_argument(
        "--replay", action="store_true", help="Rebuild the source matches from AIDev"
    )
    args = parser.parse_args()
    if args.replay:
        save(OBSERVATIONS, collect(), args.check)
    save(RESULT, study(json.loads(OBSERVATIONS.read_text())), args.check)

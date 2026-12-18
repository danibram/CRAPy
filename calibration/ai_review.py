"""Reproduce the separate blind AI review and project-held-out calibration."""

import argparse
import json
from collections import Counter, defaultdict
from pathlib import Path

import numpy as np
from ballot import consensus, packet_contents
from confirmation import (
    KIT,
    REPORT,
    batches,
    draw,
    fixed_comparison,
    freeze,
    meets,
    stratum,
    weighted_summary,
    weights,
)
from corpus import BASE, METRICS, sha
from language_profiles import LANGUAGES, save
from review import FACTORS, OBSERVATIONS, rules, uncertainty
from review_pairs import RULES

REVIEWERS = ("ai-alpha", "ai-bravo", "ai-charlie")
VOTES = BASE / "calibration/ai-votes.jsonl"
OUTPUT = BASE / "research/ai-review.json"


def panel(key, forms, reviewers=REVIEWERS):
    groups = dict(batches(key["cases"]))
    expected = {(reviewer, batch) for reviewer in reviewers for batch in groups}
    summary, strict = consensus(key, forms, reviewer_type="ai")
    decisions = defaultdict(dict)
    for form in forms:
        reviewer, batch = form["reviewer"], form["batch"]
        if (reviewer, batch) not in expected:
            raise ValueError("Unexpected AI reviewer or form")
        expected.remove((reviewer, batch))
        if [v["id"] for v in form["votes"]] != groups[batch]:
            raise ValueError(f"Wrong tasks in {reviewer}/{batch}")
        for vote in form["votes"]:
            decisions[vote["id"]][reviewer] = vote["decision"]
    if expected:
        raise ValueError(f"Missing {len(expected)} AI forms")
    majority = []
    for item, case in key["cases"].items():
        tally = Counter(decisions[item].values())
        for label in ("review", "continue"):
            if tally[label] >= 2:
                majority.append({**case, "item": item, "assessment": label})
    return summary, decisions, strict, majority


def choose_factor(flags, y, w):
    if not y.any() or y.all():
        return None
    sensitivity = np.average(flags[y], axis=0, weights=w[y])
    specificity = np.average(~flags[~y], axis=0, weights=w[~y])
    score = (sensitivity + specificity) / 2
    return int(np.flatnonzero(score >= score.max() - 1e-12)[0])


def predict(projects, flags, y, w):
    selected = {}
    predicted = np.empty_like(y)
    for project in sorted(set(projects)):
        test = projects == project
        index = choose_factor(flags[~test], y[~test], w[~test])
        if index is None:
            return None, {}
        predicted[test] = flags[test, index]
        selected[project] = FACTORS[index]
    return predicted, selected


def calibrate(cases, policy):
    projects = np.array([c["project"] for c in cases])
    y = np.array([c["assessment"] == "review" for c in cases], dtype=bool)
    w = weights(cases)
    grid = rules(policy)
    values = np.array([c["counts"] for c in cases])
    flags = (values[:, None, :] > grid).any(axis=2)
    base = flags[:, 0]
    predicted, factors = predict(projects, flags, y, w)
    if predicted is None:
        return {"status": "insufficient_projects"}
    result = weighted_summary(y, predicted, w)
    interval = uncertainty(projects, y, base, predicted, sample_weight=w)
    omitted = {}
    for project in sorted(set(projects)):
        keep = projects != project
        refit, _ = predict(projects[keep], flags[keep], y[keep], w[keep])
        if refit is None:
            omitted[project] = None
        else:
            a = weighted_summary(y[keep], base[keep], w[keep])
            b = weighted_summary(y[keep], refit, w[keep])
            omitted[project] = round(b["balanced_accuracy"] - a["balanced_accuracy"], 5)
    index = choose_factor(flags, y, w)
    return {
        "status": "exploratory_ai_only",
        "held_out": result,
        "fold_factors": factors,
        "all_projects_factor": FACTORS[index],
        "all_projects_limits": dict(zip(METRICS, grid[index].tolist(), strict=True)),
        **interval,
        "delta_without_each_project": omitted,
        "meets_numeric_targets": meets(result),
        "stable_improvement": interval["delta_balanced_accuracy_95"][0] > 0
        and all(d is not None and d > 0 for d in omitted.values()),
    }


def comparison(tasks, resolved, lang, policy, checks=RULES, *, tune=False):
    cases = [c for c in resolved if c["language"] == lang]
    missing = set(map(stratum, tasks.values())) - set(map(stratum, cases))
    result = {
        "resolved": len(cases),
        "requests": sum(c["assessment"] == "review" for c in cases),
        "missing_groups": len(missing),
    }
    if missing:
        return {**result, "status": "insufficient_consensus"}
    result.update(fixed_comparison(cases, lang, policy, checks))
    if tune and "default" in result:
        result["scaled"] = calibrate(cases, policy)
    return result


def study(
    key,
    forms,
    policy,
    *,
    reviewers=REVIEWERS,
    languages=LANGUAGES,
    checks=RULES,
    tune=True,
):
    summary, decisions, strict, majority = panel(key, forms, reviewers)
    reports = {}
    for lang in languages:
        tasks = {i: c for i, c in key["cases"].items() if c["language"] == lang}
        tallies = [Counter(decisions[i].values()) for i in tasks]
        reports[lang] = {
            "tasks": len(tasks),
            "split": sum("review" in t and "continue" in t for t in tallies),
            "by_agent": {
                r: dict(Counter(decisions[i][r] for i in tasks)) for r in reviewers
            },
            "strict": comparison(tasks, strict, lang, policy, checks),
            "majority": comparison(tasks, majority, lang, policy, checks, tune=tune),
        }
    return {
        "reviewer_type": "ai",
        "human_votes": 0,
        "study": key["study"],
        "forms": len(forms),
        **summary,
        "languages": reports,
    }


def original_key():
    path = KIT / "key.json"
    if path.exists():
        key = json.loads(path.read_text())
    else:
        _, key = packet_contents(draw())
    save(REPORT, freeze(key), True)
    return key


def collect(directory, key, votes, report, **options):
    policy = json.loads(OBSERVATIONS.read_text())["header"]["policy"]
    if directory:
        forms = [json.loads(p.read_text()) for p in sorted(directory.glob("*/*.json"))]
    else:
        forms = [json.loads(line) for line in votes.read_text().splitlines()]
    result = study(key, forms, policy, **options)
    if directory:
        with votes.open("x") as archive:
            for form in forms:
                print(
                    json.dumps(form, sort_keys=True, separators=(",", ":")),
                    file=archive,
                )
    return {
        "inputs": {p.name: sha(p) for p in (votes, report)},
        **result,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true")
    mode.add_argument("--collect", type=Path, help="Archive a complete AI panel once")
    args = parser.parse_args()
    save(OUTPUT, collect(args.collect, original_key(), VOTES, REPORT), args.check)

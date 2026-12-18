"""Fit monotone, outcome-specific models and test each on unseen projects."""

import argparse
import json

import numpy as np
from check_v3 import GROUPS, losses
from corpus import BASE, METRICS, Engine, sha, study_lock
from human import LOCK, comprehension, download, maintainability, priority
from scales_v3 import OUTPUT as V3
from scales_v3 import V2
from scipy.stats import spearmanr
from sklearn.metrics import average_precision_score
from validate import SEED, observations
from weights import RIDGE, model

RESULT = BASE / "research/objective-results.json"
COUNTS = tuple(k for k in METRICS if k != "identical_branches")
DIMENSIONS = tuple(GROUPS)
DESIGNS = {
    "training_mean": (),
    "body_lines": ("code_lines",),
    "v2": ("v2",),
    "v3": ("v3",),
    "counts": COUNTS,
    "dimensions": DIMENSIONS,
    "combined": COUNTS + DIMENSIONS,
}
DRAWS = 5000


def features(units, scope):
    if (
        not units
        or scope not in ("file", "method")
        or any(not unit or (scope == "method" and len(unit) != 1) for unit in units)
    ):
        raise ValueError("Expected complete observations at a single scope")
    rows = [r for unit in units for r in unit]
    if any(len(r) != len(METRICS) + 1 or r[-1] is None for r in rows):
        raise ValueError("Missing v3 measurements")
    starts = np.cumsum([0] + [len(u) for u in units[:-1]])
    raw = np.array([r[:-1] for r in rows], dtype=float)
    totals = np.add.reduceat(raw, starts, axis=0)
    values = dict(zip(METRICS, np.log1p(totals).T, strict=True))
    scores = losses(rows, json.loads(V2.read_text()), json.loads(V3.read_text()))
    for name in ("v2", "v3", *DIMENSIONS):
        loss = scores[name] / 100
        values[name] = (
            np.log1p(np.add.reduceat(loss, starts)) if scope == "file" else loss
        )
    if not all(np.isfinite(v).all() for v in values.values()):
        raise ValueError("Nonfinite observation")
    return {
        name: np.column_stack([values[k] for k in keys])
        if keys
        else np.zeros((len(units), 1))
        for name, keys in DESIGNS.items()
    }


def fit_folds(x, y, groups):
    projects = np.unique(groups)
    if len(projects) < 2 or not np.all((0 <= y) & (y <= 1)):
        raise ValueError("Expected at least two projects and ratings in [0,1]")
    predictions = np.empty(len(y))
    coefficients = []
    errors = []
    for project in projects:
        test = groups == project
        intercept, slopes = model(x[~test], y[~test])
        predictions[test] = np.clip(intercept + x[test] @ slopes, 0, 1)
        coefficients.append(slopes)
        errors.append(np.abs(y[test] - predictions[test]).mean())
    return predictions, np.array(errors), np.array(coefficients)


def paired(first, reference):
    diff = first - reference
    sample = np.random.default_rng(SEED).choice(diff, size=(DRAWS, len(diff)))
    return {
        "delta_mae": round(float(diff.mean()), 7),
        "improved": int((diff < -1e-10).sum()),
        "worsened": int((diff > 1e-10).sum()),
        "bootstrap_95": np.quantile(sample.mean(axis=1), [0.025, 0.975])
        .round(7)
        .tolist(),
    }


def rank(y, estimates, groups, target):
    if target in ("long_method_priority", "long_method"):
        high = y >= 2 / 3
        out = {"pooled_ap": round(float(average_precision_score(high, estimates)), 6)}
        if target == "long_method_priority":
            ap = []
            for group in np.unique(groups):
                ix = groups == group
                if len(np.unique(high[ix])) == 2:
                    ap.append(average_precision_score(high[ix], estimates[ix]))
            out["macro_ap"] = round(float(np.mean(ap)), 6)
            out["eligible_projects"] = len(ap)
        return out
    return {
        "pooled_spearman": round(float(spearmanr(y, estimates).statistic), 6)
        if np.ptp(estimates) > 0 and np.ptp(y) > 0
        else None
    }


def evaluate(designs, y, groups, target):
    projects = np.unique(groups)
    report = {}
    errors = {}
    for name, x in designs.items():
        prediction, error, folds = fit_folds(x, y, groups)
        errors[name] = error
        item = {
            "macro_mae": round(float(error.mean()), 7),
            **rank(y, prediction, groups, target),
        }
        if name in ("dimensions", "combined"):
            intercept, slopes = model(x, y)
            item["refit"] = {
                "intercept": round(float(intercept), 9),
                "slopes": dict(
                    zip(DESIGNS[name], slopes.round(9).tolist(), strict=True)
                ),
            }
            item["positive_folds"] = dict(
                zip(DESIGNS[name], (folds > 1e-10).sum(axis=0).tolist(), strict=True)
            )
        report[name] = item
    for name in ("dimensions", "combined"):
        report[name]["against"] = {
            k: paired(errors[name], errors[k])
            for k in ("body_lines", "v2", "v3", "counts")
        }
    return {
        "models": report,
        "project_mae": {
            p: {name: round(float(err[i]), 7) for name, err in errors.items()}
            for i, p in enumerate(projects)
        },
    }


def study(data, scope, language):
    groups = np.array([g for g, _, _ in data])
    units = [rows for _, rows, _ in data]
    x = features(units, scope)
    results = {}
    for target in data[0][2]:
        y = np.array([labels[target] for _, _, labels in data], dtype=float)
        results[target] = {
            "observations": len(y),
            "projects": len(np.unique(groups)),
            "language": language,
            "scope": scope,
            **evaluate(x, y, groups, target),
        }
        print(
            target,
            {k: r["macro_mae"] for k, r in results[target]["models"].items()},
            flush=True,
        )
    return results


def inputs():
    return {
        p.name: sha(p)
        for p in (LOCK, BASE / "calibration/mlcq-lock.tsv", V2, V3, study_lock())
    }


def run():
    download()
    results = {}
    with Engine(experimental=True) as engine:
        for collect, scope, language in [
            (comprehension, "method", "java"),
            (maintainability, "file", "java"),
            (priority, "method", "csharp"),
        ]:
            data, _ = collect(engine)
            results.update(
                study(
                    [
                        (g, [row[3:] for row in rows], labels)
                        for g, rows, labels in data
                    ],
                    scope,
                    language,
                )
            )
    rows, _, header = observations(experimental=True)
    if header != engine.header:
        raise ValueError("Mixed analyzer versions")
    results.update(
        study(
            [(g, [values], {"long_method": label}) for g, label, values in rows],
            "method",
            "java",
        )
    )
    return {
        "ridge": RIDGE,
        "bootstrap_draws": DRAWS,
        "seed": SEED,
        "header": header,
        "inputs": inputs(),
        "outcomes": results,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    content = json.dumps(run(), sort_keys=True, allow_nan=False, indent=2) + "\n"
    if args.check:
        if RESULT.read_text() != content:
            raise SystemExit("Objective evaluation changed")
    else:
        RESULT.write_text(content)

"""Estimate separate, nonnegative weights for each human judgment offline."""

import json

import numpy as np
from corpus import BASE, METRICS, Engine, sha, study_lock
from human import LOCK, comprehension, download, maintainability, priority
from scipy.optimize import nnls
from sklearn.metrics import average_precision_score
from validate import equal_penalty, signal_penalties

RIDGE = 0.01
OUTPUT = BASE / "research/human-results.json"


def model(x, y):
    """Fit on training rows only. Return slopes in the original feature units."""
    center = x.mean(axis=0)
    scale = x.std(axis=0)
    scale[scale < 1e-12] = 1
    augmented = np.vstack(
        [(x - center) / scale, np.eye(x.shape[1]) * np.sqrt(len(y) * RIDGE)]
    )
    target = np.concatenate([y - y.mean(), np.zeros(x.shape[1])])
    slopes = nnls(augmented, target)[0] / scale
    return y.mean() - center @ slopes, slopes


def features(data, policy):
    totals = []
    current = []
    penalties = []
    for _, rows, _ in data:
        raw = np.array([row[3:] for row in rows], dtype=int)
        totals.append(np.log1p(raw.sum(axis=0)))
        current.append(equal_penalty(raw, policy).mean() / 100)
        penalties.append(signal_penalties(raw, policy).mean(axis=0) / 100)
    totals = np.array(totals)
    size = totals[:, [METRICS.index("code_lines")]]
    return {
        "training_mean": np.zeros((len(data), 1)),
        "body_lines": size,
        "size_and_count": np.column_stack(
            [size, np.log1p([len(rows) for _, rows, _ in data])]
        ),
        "raw_totals": totals,
        "raw_without_identical": np.delete(
            totals, METRICS.index("identical_branches"), axis=1
        ),
        "v1": np.array(current)[:, None],
        "equal_unrounded": np.mean(penalties, axis=1, keepdims=True),
        "reweighted": np.array(penalties),
    }


def describe(fitted):
    offset, slopes = fitted
    total = slopes.sum()
    return {
        "intercept": round(float(offset), 7),
        "slopes": dict(zip(METRICS, slopes.round(7).tolist())),
        "shares": dict(zip(METRICS, (slopes / total).round(6).tolist()))
        if total > 0
        else None,
    }


def evaluate(features, y, groups, high_priority=False):
    folds = {}
    weights = {}
    raw_weights = {}
    for project in sorted(set(groups.tolist())):
        test = groups == project
        train = ~test
        if not train.any():
            raise ValueError("Need distinct training projects")
        fold = {"observations": int(test.sum()), "mae": {}}
        if high_priority:
            positives = y[test] >= 2 / 3
            fold["high_priority"] = int(positives.sum())
            if positives.any() and not positives.all():
                fold["average_precision"] = {}
        for name, x in features.items():
            offset, slopes = model(x[train], y[train])
            prediction = np.clip(offset + x[test] @ slopes, 0, 1)
            fold["mae"][name] = float(np.abs(y[test] - prediction).mean())
            if "average_precision" in fold:
                fold["average_precision"][name] = round(
                    float(average_precision_score(positives, prediction)), 6
                )
            if name == "reweighted":
                weights[project] = describe((offset, slopes))
            elif name == "raw_totals":
                raw_weights[project] = describe((offset, slopes))
        folds[project] = fold

    def average(key):
        return {
            name: round(
                float(np.mean([f[key][name] for f in folds.values() if key in f])), 6
            )
            for name in features
        }

    report = {
        "macro_mae": average("mae"),
        "projects_improved_by_reweighting": {
            name: sum(
                f["mae"]["reweighted"] + 1e-10 < f["mae"][name] for f in folds.values()
            )
            for name in features
            if name != "reweighted"
        },
        "refit_all": describe(model(features["reweighted"], y)),
        "raw_totals_refit": describe(model(features["raw_totals"], y)),
        "raw_totals_by_held_out_project": raw_weights,
        "raw_totals_improved_over_size": sum(
            f["mae"]["raw_totals"] + 1e-10 < f["mae"]["body_lines"]
            for f in folds.values()
        ),
        "weights_by_held_out_project": weights,
        "held_out": folds,
    }
    if "raw_without_identical" in features:
        offset, slopes = model(features["raw_without_identical"], y)
        report["raw_without_identical_refit"] = describe(
            (offset, np.insert(slopes, METRICS.index("identical_branches"), 0.0))
        )
    if high_priority:
        report["macro_average_precision"] = average("average_precision")
    for f in folds.values():
        f["mae"] = {k: round(v, 6) for k, v in f["mae"].items()}
    return report


def experiment(engine, collect):
    data, counts = collect(engine)
    groups = np.array([d[0] for d in data])
    x = features(data, engine.header["policy"])
    info = {
        "selection": counts,
        "observations": len(data),
        "projects": len(set(groups)),
        "measured_functions": sum(len(r) for _, r, _ in data),
        "units_above_limit": dict(
            zip(METRICS, (x["reweighted"] > 0).sum(axis=0).tolist())
        ),
        "units_nonzero": dict(zip(METRICS, (x["raw_totals"] > 0).sum(axis=0).tolist())),
        "units_at_full_health": int((x["v1"] == 0).sum()),
        "outcomes": {},
    }
    for name in data[0][2]:
        y = np.array([labels[name] for _, _, labels in data])
        if not np.all((0 <= y) & (y <= 1)):
            raise ValueError(f"Invalid target {name}")
        out = evaluate(x, y, groups, name == "long_method_priority")
        if name == "long_method_priority":
            out["high_priority_at_full_health"] = int(
                np.sum((y >= 2 / 3) & (x["v1"][:, 0] == 0))
            )
            out["high_priority_total"] = int(np.sum(y >= 2 / 3))
        info["outcomes"][name] = out
        print(
            name,
            len(y),
            out["macro_mae"],
            out["projects_improved_by_reweighting"],
            flush=True,
        )
    return info


def run():
    download()
    with Engine() as engine:
        return {
            "header": engine.header,
            "lock_sha256": sha(LOCK),
            "cargo_lock_sha256": sha(study_lock()),
            "ridge": RIDGE,
            "runtime_weights_changed": False,
            "experiments": {
                fn.__name__: experiment(engine, fn)
                for fn in [comprehension, maintainability, priority]
            },
        }


if __name__ == "__main__":
    results = run()
    OUTPUT.write_text(
        json.dumps(results, indent=2, sort_keys=True, allow_nan=False) + "\n"
    )

"""Estimate generalization to held-out Java projects for one human judgment."""

import json
from collections import Counter

import numpy as np
from corpus import BASE, CACHE, METRICS, Engine, sha
from labels import CSV_SHA, fetch, locked
from sklearn.linear_model import LogisticRegression
from sklearn.metrics import average_precision_score, brier_score_loss, roc_auc_score
from sklearn.model_selection import StratifiedGroupKFold
from sklearn.pipeline import make_pipeline
from sklearn.preprocessing import StandardScaler

SEED = 437
RESAMPLES = 1000


def observations(*, experimental=False):
    counts = Counter()
    seen = set()
    rows = []
    with Engine(experimental=experimental) as engine:
        for sample in locked():
            sid, project, _, start, end, label, digest = sample
            if digest == "unavailable":
                counts["unavailable"] += 1
                continue
            fetch(sample)
            try:
                code = (CACHE / "java" / (sid + ".java")).read_bytes().decode("utf-8")
            except UnicodeError:
                counts["invalid_utf8"] += 1
                continue
            result = engine.scan("Sample.java", code)
            if "error" in result:
                counts["parse_error"] += 1
                continue
            matches = [r for r in result["rows"] if r[:2] == [start, end]]
            if len(matches) != 1:
                counts["ambiguous_or_missing"] += 1
                continue
            _, _, body, *values = matches[0]
            if body in seen:
                counts["duplicate_body"] += 1
                continue
            seen.add(body)
            rows.append((project.lower(), label, values))
    return rows, dict(counts), engine.header


def split_folds(x, y, groups):
    splitter = StratifiedGroupKFold(n_splits=5, shuffle=True, random_state=SEED)
    for train, test in splitter.split(x, y, groups):
        if set(groups[train]) & set(groups[test]):
            raise ValueError("Overlapping projects")
        yield train, test


def predict(x, y, folds):
    predictions = np.empty(len(y))
    coefficients = []
    for train, test in folds:
        model = make_pipeline(
            StandardScaler(), LogisticRegression(C=1.0, max_iter=1000)
        )
        model.fit(x[train], y[train])
        predictions[test] = model.predict_proba(x[test])[:, 1]
        coefficients.append(model[-1].coef_[0])
    return predictions, np.array(coefficients)


def bootstrap_difference(y, groups, multi, size):
    ids, index = np.unique(groups, return_inverse=True)
    rng = np.random.default_rng(SEED)
    differences = []
    for _ in range(RESAMPLES):
        weights = rng.multinomial(len(ids), np.full(len(ids), 1 / len(ids)))[index]
        if len(set(y[weights > 0])) == 2:
            a = average_precision_score(y, multi, sample_weight=weights)
            b = average_precision_score(y, size, sample_weight=weights)
            differences.append(a - b)
    return [round(float(v), 5) for v in np.quantile(differences, [0.025, 0.975])]


def signal_penalties(x, policy):
    limits = np.array([policy[key] for key in METRICS])
    scales = np.maximum(1, limits)
    excess = np.clip(x - limits, 0, scales)
    return (100 * excess + scales - 1) // scales


def equal_penalty(x, policy):
    penalties = signal_penalties(x, policy)
    return ((penalties.sum(axis=1) + len(METRICS) - 1) // len(METRICS))[:, None]


def classification(y, predicted):
    tp = int(np.sum((y == 1) & predicted))
    fp = int(np.sum((y == 0) & predicted))
    fn = int(np.sum((y == 1) & ~predicted))
    tn = int(np.sum((y == 0) & ~predicted))
    return {
        "true_positives": tp,
        "false_positives": fp,
        "false_negatives": fn,
        "true_negatives": tn,
        "precision": round(tp / (tp + fp), 5) if tp + fp else None,
        "recall": round(tp / (tp + fn), 5),
        "false_positive_rate": round(fp / (fp + tn), 5),
    }


def choose_line_limit(lines, y):
    # Maximize sensitivity plus specificity. On ties, flag fewer methods.
    candidates = np.unique(np.append(lines, 0))
    predicted = lines[:, None] > candidates
    positives = y == 1
    tp = predicted[positives].sum(axis=0)
    fp = predicted[~positives].sum(axis=0)
    score = tp * (~positives).sum() - fp * positives.sum()
    return int(candidates[score == score.max()][-1])


def line_rules(x, y, folds, policy):
    lines = x[:, METRICS.index("code_lines")]
    out_of_fold = np.zeros(len(y), dtype=bool)
    limits = []
    for train, test in folds:
        limit = choose_line_limit(lines[train], y[train])
        out_of_fold[test] = lines[test] > limit
        limits.append(limit)
    return {
        "fitted_limits": limits,
        "refit_all": choose_line_limit(lines, y),
        "fitted": classification(y, out_of_fold),
        "current_default": classification(y, lines > policy["code_lines"]),
    }


def validate():
    rows, skipped, header = observations()
    project, label, features = zip(*rows)
    groups, y, x = np.array(project), np.array(label), np.array(features)
    folds = list(split_folds(x, y, groups))
    predictors = np.log1p(x)
    models = {
        "lines": predictors[:, [METRICS.index("code_lines")]],
        "cyclomatic": predictors[:, [0]],
        "equal_penalty": equal_penalty(x, header["policy"]),
        "all_seven": predictors,
    }
    out = {
        "target": "MLCQ long method, majority of at least two reviewers",
        "dataset_sha256": CSV_SHA,
        "sources_sha256": sha(BASE / "calibration/mlcq-lock.tsv"),
        "seed": SEED,
        "bootstrap_draws": RESAMPLES,
        "skipped": skipped,
        "header": header,
        "projects": len(set(groups)),
        "positives": int(y.sum()),
        "observations": len(y),
        "folds": [
            {
                "projects": len(set(groups[t])),
                "methods": len(t),
                "positives": int(y[t].sum()),
            }
            for _, t in folds
        ],
        "scores": {},
    }
    out["length_gate"] = line_rules(x, y, folds, header["policy"])
    predictions = {}
    for name, values in models.items():
        p, coef = predict(values, y, folds)
        predictions[name] = p
        out["scores"][name] = {
            "average_precision": round(float(average_precision_score(y, p)), 5),
            "roc_auc": round(float(roc_auc_score(y, p)), 5),
            "brier": round(float(brier_score_loss(y, p)), 5),
        }
        if name == "all_seven":
            out["standardized_coefficients_by_fold"] = dict(
                zip(METRICS, coef.T.round(5).tolist())
            )
    out["ap_change_without_metric"] = {}
    for j, key in enumerate(METRICS):
        ablated, _ = predict(np.delete(predictors, j, axis=1), y, folds)
        delta = average_precision_score(y, ablated) - average_precision_score(
            y, predictions["all_seven"]
        )
        out["ap_change_without_metric"][key] = round(float(delta), 5)
    out["ap_difference_95pct_all_minus_lines"] = bootstrap_difference(
        y, groups, predictions["all_seven"], predictions["lines"]
    )
    out["runtime_weights_changed"] = False
    return out


if __name__ == "__main__":
    result = validate()
    path = BASE / "research/mlcq-results.json"
    path.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")
    profile = BASE / "profiles/mlcq-java-v1/length.toml"
    profile.parent.mkdir(parents=True, exist_ok=True)
    profile.write_text(
        "# Experimental Java long-method rule. Other limits inherit CRAPy defaults.\n"
        "# See research/methodology.md for validation and sampling limits.\n"
        f"code_lines = {result['length_gate']['refit_all']}\n"
    )
    print(
        result["observations"],
        result["projects"],
        result["scores"],
        result["ap_difference_95pct_all_minus_lines"],
    )

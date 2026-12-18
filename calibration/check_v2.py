"""Compare the fixed structural scores on human-rated methods."""

import json

import numpy as np
from corpus import BASE, METRICS, Engine, sha
from export_models import OUTPUT, export
from human import comprehension, download, priority
from scipy.stats import spearmanr
from sklearn.metrics import average_precision_score
from validate import equal_penalty, observations

RESULT = BASE / "research/structural-v2-results.json"


def health(x, scales):
    baseline = np.array([1, 0, 0, 1, 0, 0, 0])
    terms = np.log1p(np.maximum(0, x - baseline)) / np.log1p(
        np.array(scales) - baseline
    )
    return 100 / (1 + terms.mean(axis=1))


def evaluate(rows, scales, policy, task):
    project, labels, values = zip(*rows)
    x = np.array(values)
    projects = np.array(project)
    y = np.array(labels)
    scores = {
        "body_lines": x[:, METRICS.index("code_lines")],
        "v1": equal_penalty(x, policy).ravel(),
        "v2": 100 - health(x, scales),
    }
    return summarize(projects, y, scores, task)


def summarize(projects, y, scores, task):
    out = {"methods": len(y), "projects": len(set(projects)), "scores": {}}
    for model, risk in scores.items():
        stats = {}
        if task == "comprehension":
            stats["pooled_spearman"] = round(float(spearmanr(y, risk).statistic), 6)
        else:
            positive = y >= 2 / 3
            stats["positives"] = int(positive.sum())
            stats["pooled_average_precision"] = round(
                float(average_precision_score(positive, risk)), 6
            )
            if task == "priority":
                eligible = [
                    projects == p
                    for p in sorted(set(projects))
                    if len(set(positive[projects == p])) == 2
                ]
                stats["macro_average_precision"] = round(
                    float(
                        np.mean(
                            [
                                average_precision_score(positive[m], risk[m])
                                for m in eligible
                            ]
                        )
                    ),
                    6,
                )
                stats["eligible_projects"] = len(eligible)
            if model != "body_lines":
                stats["positives_at_100"] = int(np.sum(positive & (risk == 0)))
        if model != "body_lines":
            stats["at_100"] = int(np.sum(risk == 0))
        out["scores"][model] = stats
    return out


def run():
    params = export()
    if params != json.loads(OUTPUT.read_text()):
        raise ValueError("Regenerate the embedded models first")
    download()
    scores = {}
    with Engine() as engine:
        for collect, target in [
            (comprehension, "verification_error"),
            (priority, "long_method_priority"),
        ]:
            data, _ = collect(engine)
            rows = [
                (group, labels[target], values[0][3:]) for group, values, labels in data
            ]
            scores[collect.__name__] = evaluate(
                rows, params["scales"], engine.header["policy"], collect.__name__
            )
    rows, _, header = observations()
    if header != engine.header:
        raise ValueError("Mixed analyzer versions")
    scores["mlcq"] = evaluate(rows, params["scales"], header["policy"], "mlcq")
    return {
        "model": "crapy-structural-v2",
        "profile_sha256": sha(OUTPUT),
        "mlcq_lock_sha256": sha(BASE / "calibration/mlcq-lock.tsv"),
        "results": scores,
    }


if __name__ == "__main__":
    RESULT.write_text(
        json.dumps(run(), sort_keys=True, indent=2, allow_nan=False) + "\n"
    )

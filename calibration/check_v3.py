"""Evaluate the fixed v3 score on the same human judgments as v2."""

import argparse
import json

import numpy as np
from check_v2 import RESULT as V2_RESULTS
from check_v2 import health, summarize
from corpus import BASE, METRICS, Engine, sha
from human import comprehension, download, maintainability, priority
from scales_v3 import EXTRA, OUTPUT, V2
from scipy.stats import spearmanr
from validate import observations

RESULT = BASE / "research/structural-v3-results.json"
GROUPS = {
    "control_flow": ["cyclomatic", "cognitive", "nesting"],
    "expressions": ["max_boolean_operators", "max_expression_operators"],
    "local_data": ["parameters", "local_dependency_edges", "local_reassignments"],
    "size": ["simple_statements"],
    "duplication": ["identical_branches", "local_duplicate_statements"],
}


def losses(rows, v2, v3):
    x = np.asarray([row[:-1] for row in rows])
    counts = dict(zip(METRICS, x.T, strict=True))
    for key in EXTRA:
        counts[key] = np.asarray([row[-1][key] for row in rows])
    terms = {}
    for key, scale in v3["scales"].items():
        baseline = int(key in ("cyclomatic", "simple_statements"))
        terms[key] = np.log1p(np.maximum(0, counts[key] - baseline)) / np.log1p(
            scale - baseline
        )
    loads = {}
    for group, metrics in GROUPS.items():
        reduce = np.max if group == "duplication" else np.mean
        loads[group] = reduce([terms[k] for k in metrics], axis=0)
    n = len(loads)
    return {
        "body_lines": counts["code_lines"],
        "v2": 100 - health(x, v2["scales"]),
        "v3": 100 - n * (100 / (n + sum(loads.values()))),
        **{k: 100 - 100 / (1 + a) for k, a in loads.items()},
    }


def methods(data, task, v2, v3):
    projects, labels, rows = zip(*data)
    kind = "comprehension" if task == "self_reported_difficulty" else task
    report = summarize(np.array(projects), np.array(labels), losses(rows, v2, v3), kind)
    if task == "self_reported_difficulty":
        return report
    previous = json.loads(V2_RESULTS.read_text())["results"][task]
    if (
        any(report["scores"][k] != previous["scores"][k] for k in ("v2", "body_lines"))
        or report["methods"] != previous["methods"]
        or report["projects"] != previous["projects"]
    ):
        raise ValueError(f"{task} does not match the v2 study")
    return report


def files(data, v2, v3):
    rows = [r[3:] for _, methods, _ in data for r in methods]
    starts = np.cumsum([0] + [len(m) for _, m, _ in data[:-1]])
    scores = {
        model: np.add.reduceat(loss, starts)
        for model, loss in losses(rows, v2, v3).items()
    }
    scores["function_count"] = [len(methods) for _, methods, _ in data]
    results = {}
    for outcome in ("maintenance_difficulty", "split_class", "perceived_difficulty"):
        y = [labels[outcome] for _, _, labels in data]
        results[outcome] = {
            model: round(float(spearmanr(y, loss).statistic), 6)
            for model, loss in scores.items()
        }
    return {
        "files": len(data),
        "projects": len({p for p, _, _ in data}),
        "pooled_spearman_sum_loss": results,
    }


def run():
    download()
    v2, v3 = [json.loads(p.read_text()) for p in (V2, OUTPUT)]
    if v3["v2_sha256"] != sha(V2) or v3["reference_sha256"] != sha(
        BASE / "research/v3-scales.json"
    ):
        raise ValueError("Rebuild v3 reference counts")
    results = {}
    with Engine(experimental=True) as engine:
        for collect, targets in (
            (
                comprehension,
                {
                    "comprehension": "verification_error",
                    "self_reported_difficulty": "self_reported_difficulty",
                },
            ),
            (priority, {"priority": "long_method_priority"}),
        ):
            data, _ = collect(engine)
            for task, target in targets.items():
                rows = [
                    (group, labels[target], values[0][3:])
                    for group, values, labels in data
                ]
                results[task] = methods(rows, task, v2, v3)
        data, _ = maintainability(engine)
        results["java_files"] = files(data, v2, v3)
    rows, _, header = observations(experimental=True)
    if header != engine.header:
        raise ValueError("Mixed analyzer versions")
    results["mlcq"] = methods(rows, "mlcq", v2, v3)
    return {
        "model": v3["id"],
        "profile_sha256": sha(OUTPUT),
        "mlcq_lock_sha256": sha(BASE / "calibration/mlcq-lock.tsv"),
        "human_lock_sha256": sha(BASE / "calibration/human-lock.tsv"),
        "results": results,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    content = json.dumps(run(), sort_keys=True, indent=2, allow_nan=False) + "\n"
    if args.check:
        if RESULT.read_text() != content:
            raise SystemExit("V3 evaluation changed")
    else:
        RESULT.write_text(content)

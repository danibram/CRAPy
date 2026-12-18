"""Measure incremental predictive value over the seven uncapped signals."""

import json

import numpy as np
from corpus import BASE, METRICS, Engine, sha, study_lock
from human import LOCK, comprehension, download, maintainability, priority
from weights import RIDGE, model

RESULT = BASE / "research/candidate-results.json"
SUM = (
    "tokens",
    "nesting_area",
    "boolean_operators",
    "simple_statements",
    "local_duplicate_statements",
    "local_reads",
    "local_reassignments",
    "tracked_variables",
    "local_dependency_edges",
)
MAX = (
    "cognitive_density",
    "max_expression_operators",
    "control_kind_entropy_bits",
    "npath",
    "max_variable_lifetime_tokens",
    "max_variable_span_tokens",
    "max_live_variables",
    "halstead_difficulty",
)


def aggregate(rows):
    raw = np.array([row[3:-1] for row in rows], dtype=float)
    if raw.shape != (len(rows), len(METRICS)):
        raise ValueError("Rebuild the measurement helper with experimental support")
    extra = {}
    for key in SUM + MAX:
        values = [row[-1][key] for row in rows]
        extra[key] = None if None in values else (sum if key in SUM else max)(values)
    return raw.sum(axis=0), extra


def held_out_error(x, y, groups):
    errors = {}
    for project in sorted(set(groups.tolist())):
        test = groups == project
        train = ~test
        offset, slopes = model(x[train], y[train])
        prediction = np.clip(offset + x[test] @ slopes, 0, 1)
        errors[project] = float(np.abs(y[test] - prediction).mean())
    return errors


def compare(x, y, groups, extra):
    available = np.isfinite(extra)
    groups = groups[available]
    x = x[available]
    y = y[available]
    extra = extra[available]
    result = {
        "observations": len(y),
        "projects": len(set(groups)),
        "nonzero": int(np.count_nonzero(extra)),
    }
    if result["projects"] < 2:
        return result
    base = held_out_error(x, y, groups)
    combined = held_out_error(np.column_stack((x, extra)), y, groups)
    changes = {k: combined[k] - base[k] for k in base}
    return dict(
        result,
        baseline_mae=round(float(np.mean(list(base.values()))), 7),
        candidate_mae=round(float(np.mean(list(combined.values()))), 7),
        delta_mae=round(float(np.mean(list(changes.values()))), 7),
        improved=sum(delta < -1e-10 for delta in changes.values()),
        worsened=sum(delta > 1e-10 for delta in changes.values()),
        project_delta={k: round(v, 7) for k, v in changes.items()},
    )


def nested_selection(x, y, groups, extras):
    """Select a complete feature or the baseline on inner training projects only."""
    folds = {}
    base = held_out_error(x, y, groups)
    for project in sorted(set(groups.tolist())):
        test = groups == project
        train = ~test

        def error(matrix, train=train):
            inner = held_out_error(matrix[train], y[train], groups[train])
            return float(np.mean(list(inner.values())))

        best = error(x)
        chosen = "baseline"
        design = x
        for name, column in sorted(extras.items()):
            if not np.isfinite(column[train]).all():
                continue
            proposal = np.column_stack((x, column))
            score = error(proposal)
            if score < best - 1e-10:
                best, chosen, design = score, name, proposal
        offset, slopes = model(design[train], y[train])
        held = design[test]
        available = np.isfinite(held).all(axis=1)
        prediction = np.empty(len(held))
        prediction[available] = np.clip(offset + held[available] @ slopes, 0, 1)
        if not available.all():
            offset, slopes = model(x[train], y[train])
            prediction[~available] = np.clip(
                offset + x[test][~available] @ slopes, 0, 1
            )
        actual = float(np.abs(y[test] - prediction).mean())
        folds[project] = {
            "selected": chosen,
            "fallback": int((~available).sum()),
            "baseline_mae": round(base[project], 7),
            "selected_mae": round(actual, 7),
            "delta_mae": round(actual - base[project], 7),
        }
    return {
        "held_out": folds,
        "baseline_mae": round(float(np.mean(list(base.values()))), 7),
        "selected_mae": round(
            float(np.mean([f["selected_mae"] for f in folds.values()])), 7
        ),
        "improved": sum(f["delta_mae"] < 0 for f in folds.values()),
        "worsened": sum(f["delta_mae"] > 0 for f in folds.values()),
    }


def study(data, target):
    raw, extra = zip(*(aggregate(rows) for _, rows, _ in data))
    x = np.log1p(raw)
    y = np.array([labels[target] for _, _, labels in data])
    groups = np.array([group for group, _, _ in data])
    candidates = {}
    columns = {}
    for name in SUM + MAX:
        values = np.log1p(np.array([e[name] for e in extra], dtype=float))
        columns[name] = values
        candidates[name] = compare(x, y, groups, values)
    replacement = x.copy()
    replacement[:, METRICS.index("code_lines")] = columns["simple_statements"]
    line_errors = held_out_error(x, y, groups)
    statement_errors = held_out_error(replacement, y, groups)
    return {
        "observations": len(y),
        "projects": len(set(groups)),
        "replace_lines_with_statements": {
            "macro_mae": round(float(np.mean(list(statement_errors.values()))), 7),
            "improved": sum(
                statement_errors[k] < line_errors[k] - 1e-10 for k in line_errors
            ),
            "project_delta": {
                k: round(statement_errors[k] - line_errors[k], 7) for k in line_errors
            },
        },
        "candidates": candidates,
        "nested": nested_selection(x, y, groups, columns),
    }


def run():
    download()
    results = {}
    with Engine(experimental=True) as engine:
        for collect, targets in [
            (comprehension, ["verification_error"]),
            (maintainability, ["maintenance_difficulty", "split_class"]),
            (priority, ["long_method_priority"]),
        ]:
            data, _ = collect(engine)
            for target in targets:
                result = study(data, target)
                results[target] = result
                print(target, result["observations"], flush=True)
    return {
        "ridge": RIDGE,
        "lock_sha256": sha(LOCK),
        "cargo_lock_sha256": sha(study_lock()),
        "model": "uncapped seven plus one",
        "header": engine.header,
        "outcomes": results,
    }


if __name__ == "__main__":
    RESULT.write_text(
        json.dumps(run(), indent=2, sort_keys=True, allow_nan=False) + "\n"
    )

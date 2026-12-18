"""Test the frozen structural scores on independent human studies."""

import argparse
import json
from collections import Counter, defaultdict

import numpy as np
from check_v3 import losses
from corpus import BASE, MANIFEST, Engine, manifest, sha
from external_data import (
    LOCK,
    archive,
    go_samples,
    js_pages,
    python_samples,
    rust_samples,
    typescript,
)
from language_profiles import PROFILE, training_bodies
from scales_v3 import OUTPUT as V3
from scales_v3 import V2
from scipy.stats import rankdata
from validate import SEED

RESULT = BASE / "research/external-results.json"
DRAWS = 2000
MODELS = ("v2", "v3", "v3_language")


def compare_models(rows, profiles, language):
    v2, v3, local = profiles
    scores = losses(rows, v2, v3)
    scores["v3_language"] = losses(rows, v2, local["languages"][language])["v3"]
    return scores


def measure(engine, path, source, seen, profiles):
    result = engine.scan(path, source)
    if "error" in result:
        return {"excluded": result["error"]}
    rows = result["rows"]
    if not rows:
        return {"excluded": "no_functions"}
    if any(not row[2] or row[-1] is None for row in rows):
        raise ValueError(f"Incomplete measurement for {path}")
    if any(row[2] in seen[result["language"]] for row in rows):
        return {"excluded": "training_overlap"}
    scores = compare_models([r[3:] for r in rows], profiles, result["language"])
    return {
        "functions": len(rows),
        "body_lines": int(scores["body_lines"].sum()),
        **{m: round(float(scores[m].sum()), 7) for m in MODELS},
        **{m + "_worst": round(float(scores[m].max()), 7) for m in MODELS},
    }


def ts_study(scan, observations):
    people, samples = observations
    tasks = defaultdict(dict)
    for task, variant, code, grades in samples:
        tasks[task][variant] = {
            "answers": len(grades),
            "correct": sum(grades),
            **scan(task + ".ts", code),
        }
    complete = [
        name
        for name, versions in tasks.items()
        if all("excluded" not in v for v in versions.values())
    ]
    return {"participants": people, "complete_pairs": sorted(complete), "tasks": tasks}


def js_study(scan, groups):
    report = {}
    for name, data in groups.items():
        valid = []
        exclusions = {}
        for i, pair in enumerate(data["pairs"], 1):
            sides = [scan("sample.js", source) for source in pair]
            if any("excluded" in side for side in sides):
                exclusions[i] = [side.get("excluded") for side in sides]
            else:
                valid.append(sides)
        result = {
            "labels": data["labels"],
            "published": data["outcomes"],
            "complete_pairs": len(valid),
            "excluded_pairs": exclusions,
        }
        if valid:
            result["mean_loss"] = {
                m: [round(float(np.mean([p[i][m] for p in valid])), 6) for i in (0, 1)]
                for m in MODELS
            }
        report[name] = result
    return report


def correlations(y, x):
    ranks = rankdata(np.column_stack([y, x]), axis=0)
    centered = ranks - ranks.mean(axis=0)
    norm = np.linalg.norm(centered, axis=0)
    if np.any(norm == 0):
        raise ValueError("Constant ranks")
    return centered[:, 0] @ centered[:, 1:] / (norm[0] * norm[1:])


def adjust_for_lines(y, x):
    ranks = rankdata(np.column_stack([y, x]), axis=0)
    design = np.column_stack([np.ones(len(ranks)), ranks[:, 1]])
    targets = np.delete(ranks, 1, axis=1)
    residuals = targets - design @ np.linalg.lstsq(design, targets, rcond=None)[0]
    return np.corrcoef(residuals.T)[0, 1:]


def python_stats(groups, ratings, x):
    repositories = np.unique(groups)
    clusters = [np.flatnonzero(groups == g) for g in repositories]
    rng = np.random.default_rng(SEED)
    values = correlations(ratings, x)
    draws = []
    adjusted_draws = []
    for _ in range(DRAWS):
        ix = np.concatenate(
            [clusters[j] for j in rng.integers(len(clusters), size=len(clusters))]
        )
        draws.append(correlations(ratings[ix], x[ix]))
        adjusted_draws.append(adjust_for_lines(ratings[ix], x[ix]))
    draws = np.array(draws)
    adjusted = adjust_for_lines(ratings, x)
    adjusted_draws = np.array(adjusted_draws)

    def estimate(value, sample):
        return {
            "spearman": round(float(value), 6),
            "bootstrap_95": np.quantile(sample, [0.025, 0.975]).round(6).tolist(),
        }

    def difference(a, b):
        return {
            "delta": round(float(values[a] - values[b]), 6),
            "bootstrap_95": np.quantile(draws[:, a] - draws[:, b], [0.025, 0.975])
            .round(6)
            .tolist(),
        }

    return {
        "repositories": len(repositories),
        "retained": len(ratings),
        "bootstrap_draws": DRAWS,
        "seed": SEED,
        "correlations": {
            key: estimate(values[i], draws[:, i])
            for i, key in enumerate(("body_lines", *MODELS))
        },
        "partial_spearman_controlling_for_lines": {
            key: estimate(adjusted[i], adjusted_draws[:, i])
            for i, key in enumerate(MODELS)
        },
        "v3_minus_v2": difference(2, 1),
        "language_minus_v3": difference(3, 2),
    }


def python_study(engine, samples, seen, profiles):
    projects = {s["project"].lower() for s in manifest()}
    bodies = set()
    excluded = Counter()
    rows = []
    for repo, code, rating in samples:
        result = engine.scan("sample.py", code)
        if repo in projects:
            excluded["known_project"] += 1
        elif "error" in result:
            excluded["parse_error"] += 1
        elif len(result["rows"]) != 1:
            excluded["not_one_function"] += 1
        else:
            row = result["rows"][0]
            if not row[2] or row[-1] is None:
                raise ValueError("Missing Python measurements")
            if row[2] in seen["python"]:
                excluded["training_overlap"] += 1
            elif row[2] in bodies:
                excluded["duplicate_body"] += 1
            else:
                bodies.add(row[2])
                rows.append((repo, 5 - rating, row[3:]))
    repos, ratings, raw = zip(*rows)
    scores = compare_models(raw, profiles, "python")
    x = np.column_stack([scores[k] for k in ("body_lines", *MODELS)])
    return {
        "received": len(samples),
        "excluded": dict(excluded),
        **python_stats(np.array(repos), np.array(ratings), x),
    }


def task_stats(tasks):
    retained = [t for t in tasks if "excluded" not in t]
    x = [[t[k] for k in ("body_lines", *MODELS)] for t in retained]
    values = correlations([t["difficulty"] for t in retained], x)
    return {
        "received": len(tasks),
        "excluded": dict(Counter(t["excluded"] for t in tasks if "excluded" in t)),
        "retained": len(retained),
        "responses": sum(t["responses"] for t in retained),
        "spearman": dict(
            zip(("body_lines", *MODELS), values.round(6).tolist(), strict=True)
        ),
    }


def go_study(scan, survey):
    respondents, samples = survey
    tasks = {}
    published = []
    for name, code, rating, count, alternate in samples:
        if not any(line.startswith("func ") for line in code.splitlines()):
            tasks[name] = {"excluded": "fragment"}
            published.append(tasks[name])
            continue
        result = scan(name, code)
        published.append({"responses": count, "difficulty": 10 - alternate, **result})
        tasks[name] = {
            "responses": respondents,
            "difficulty": 10 - rating,
            **result,
        }
    return {
        "respondents": respondents,
        "training_csv_sensitivity": task_stats(published),
        **task_stats(list(tasks.values())),
        "tasks": tasks,
    }


def rust_study(scan, samples):
    groups = defaultdict(list)
    for _, code, compiles, n, accuracy in samples:
        result = scan("quiz.rs", code)
        task = {"difficulty": 1 - accuracy, "responses": n, **result}
        groups["compiles" if compiles else "does_not_compile"].append(task)
        groups["all"].append(task)
    return {name: task_stats(tasks) for name, tasks in groups.items()}


def run():
    sources = json.loads(LOCK.read_text())
    profiles = [json.loads(path.read_text()) for path in (V2, V3, PROFILE)]
    with archive(sources["typescript"]) as z:
        ts = typescript(z)
    with archive(sources["python"]) as z:
        py = python_samples(z)
    with archive(sources["go"]) as z:
        go = go_samples(z)
    rust = rust_samples(sources["rust"])
    js = js_pages(sources["javascript"])
    seen = training_bodies()
    with Engine(experimental=True) as engine:

        def scan(path, code):
            return measure(engine, path, code, seen, profiles)

        return {
            "inputs": {
                p.name: sha(p)
                for p in (LOCK, MANIFEST, V2, V3, PROFILE, BASE / "Cargo.lock")
            },
            "header": engine.header,
            "rust": rust_study(scan, rust),
            "go": go_study(scan, go),
            "typescript": ts_study(scan, ts),
            "javascript": js_study(scan, js),
            "python": python_study(engine, py, seen, profiles),
        }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    content = json.dumps(run(), sort_keys=True, allow_nan=False, indent=2) + "\n"
    if args.check:
        if RESULT.read_text() != content:
            raise SystemExit("External validation has changed")
    else:
        RESULT.write_text(content)

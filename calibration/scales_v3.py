"""Measure reference counts for the experimental multidimensional score."""

import json
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from statistics import median

from corpus import BASE, MANIFEST, METRICS, manifest, measure_project, sha, study_lock
from fit import curves, cutoff, prepare

OUTPUT = BASE / "profiles/models-v3.json"
V2 = BASE / "profiles/models-v2.json"
EXTRA = (
    "max_expression_operators",
    "local_dependency_edges",
    "local_reassignments",
    "simple_statements",
    "local_duplicate_statements",
)


def measure(spec):
    data = measure_project(spec, experimental=True)
    for row in data["rows"]:
        extra = row.pop()
        row.extend(extra[key] for key in EXTRA)
    values, _, stats = prepare(data, set(), metrics=METRICS + EXTRA)
    print(spec["project"], len(values), flush=True)
    return spec, values, stats


def anchors(projects):
    result = {}
    for i, key in enumerate(METRICS + EXTRA):
        values, hist = curves(projects, i)
        result[key] = cutoff(values, hist.mean(axis=0), 90)
    return result


def build():
    train = [s for s in manifest() if s["split"] == "train"]
    groups = defaultdict(list)
    counts = {}
    with ThreadPoolExecutor(4) as pool:
        for spec, values, stats in pool.map(measure, train):
            groups[spec["language"]].append(values)
            counts[spec["language"] + "/" + spec["project"]] = stats
    reference = {lang: anchors(group) for lang, group in groups.items()}
    report = {
        "training": counts,
        "p90": reference,
        "manifest_sha256": sha(MANIFEST),
        "lock_sha256": sha(study_lock()),
    }
    path = BASE / "research/v3-scales.json"
    path.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")
    v2 = json.loads(V2.read_text())
    scales = dict(zip(v2["metrics"], v2["scales"], strict=True))
    del scales["code_lines"]
    for name in EXTRA:
        scales[name] = max(
            2 if name == "simple_statements" else 1,
            median(r[name] for r in reference.values()),
        )
    profile = {
        "id": "crapy-structural-v3",
        "scales": scales,
        "reference_sha256": sha(path),
        "v2_sha256": sha(V2),
    }
    OUTPUT.write_text(json.dumps(profile, indent=2) + "\n")


if __name__ == "__main__":
    build()

"""Measure optional warnings on popular repositories and blind AI decisions."""

import argparse
import json
import tomllib

import ai_strict
import numpy as np
from ballot import consensus
from corpus import BASE, MANIFEST, METRICS, manifest, measure_project, sha
from fit import prepare
from language_profiles import LANGUAGES, save
from review import OBSERVATIONS, rules

OUTPUT = BASE / "research/advisories.json"
PROJECTS = {
    "chartjs/Chart.js",
    "nodejs/node",
    "ReactiveX/rxjs",
    "trpc/trpc",
    "go-gorm/gorm",
    "caddyserver/caddy",
    "fastapi/fastapi",
    "pydantic/pydantic",
    "rust-lang/rust-analyzer",
    "rust-lang/cargo",
}
TRIALS = {"code_lines": 40, "cyclomatic": 8, "parameters": 3}


def compare(counts, limits, labels=None):
    flagged = (counts > limits).any(axis=1)
    result = {"functions": len(counts), "default_reviews": int(flagged.sum())}
    for metric, limit in TRIALS.items():
        warned = ~flagged & (counts[:, METRICS.index(metric)] > limit)
        result[metric] = {"warnings": int(warned.sum())}
        if labels is not None:
            result[metric].update(
                requested=int((warned & labels).sum()),
                accepted=int((warned & ~labels).sum()),
            )
    return result


def projects(header, limits):
    results = {}
    for spec in manifest():
        if spec["project"] not in PROJECTS:
            continue
        data = measure_project(spec, published_sample=False)
        if data["header"] != header or spec["split"] != "train":
            raise ValueError(f"Unexpected project data for {spec['project']}")
        counts, _, stats = prepare(data, set())
        results[spec["project"]] = {
            "version": spec["version"],
            "language": spec["language"],
            "roots": spec["roots"],
            "parsed_files": stats["parsed_files"],
            "rejected_files": stats["rejected_files"],
            **compare(counts, limits),
        }
    if set(results) != PROJECTS:
        raise ValueError("Missing repository")
    return results


def run():
    config = tomllib.loads(ai_strict.WARNING_PROFILE.read_text())
    if config != {"warn": {"code_lines": TRIALS["code_lines"]}}:
        raise ValueError("Unexpected advisory profile")
    header = json.loads(OBSERVATIONS.read_text())["header"]
    limits = rules(header["policy"])[0]
    key_path = ai_strict.KIT / "key.json"
    key = json.loads(key_path.read_text()) if key_path.exists() else ai_strict.draw()[1]
    save(ai_strict.PROTOCOL, ai_strict.freeze(key), True)
    strict = json.loads(ai_strict.OUTPUT.read_text())
    if strict["study"] != key["study"] or strict["inputs"] != {
        p.name: sha(p) for p in (ai_strict.PROTOCOL, ai_strict.VOTES)
    }:
        raise ValueError("Strict panel changed")
    forms = [json.loads(line) for line in ai_strict.VOTES.read_text().splitlines()]
    _, agreed = consensus(key, forms, reviewer_type="ai")
    languages = {}
    for lang in LANGUAGES:
        rows = [r for r in agreed if r["language"] == lang]
        result = compare(
            np.array([r["counts"] for r in rows]),
            limits,
            np.array([r["assessment"] == "review" for r in rows]),
        )
        baseline = strict["languages"][lang]["strict"]
        a, b = (baseline[name]["raw"] for name in ("default", "candidate"))
        if (
            len(rows) != baseline["resolved"]
            or result["code_lines"]["requested"] != b["caught"] - a["caught"]
            or result["code_lines"]["accepted"]
            != b["flagged_approvals"] - a["flagged_approvals"]
        ):
            raise ValueError(f"Inconsistent warning counts for {lang}")
        languages[lang] = result
    return {
        "inputs": {
            p.name: sha(p)
            for p in (
                MANIFEST,
                ai_strict.OUTPUT,
                ai_strict.WARNING_PROFILE,
                OBSERVATIONS,
            )
        },
        "trials": TRIALS,
        "projects": projects(header, limits),
        "strict_ai_consensus": languages,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    save(OUTPUT, run(), args.check)

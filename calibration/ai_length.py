"""Check the exploratory JS and TS line limit on a separate blind AI sample."""

import argparse
import json
import random
from collections import Counter
from pathlib import Path

import numpy as np
from ai_review import VOTES as ORIGINAL_VOTES
from ai_review import collect, comparison, original_key, panel
from ballot import holdout, packet_contents
from confirmation import KIT, PER_STRATUM, added, replay, sample_project, write_batches
from corpus import BASE, MANIFEST, METRICS, Engine, manifest, sha
from language_profiles import save
from review import OBSERVATIONS, SEED, rules, summarize, uncertainty
from review_data import REQUESTS
from review_pairs import key_digest

ROOT = KIT.parent / "ai-length"
REPORT = BASE / "research/ai-length-sample.json"
CHECKS = {lang: ("code_lines", 40) for lang in ("javascript", "typescript")}
REVIEWERS = ("ai-delta", "ai-echo", "ai-foxtrot")
VOTES = BASE / "calibration/ai-length-votes.jsonl"
OUTPUT = BASE / "research/ai-length.json"
PROFILE = BASE / "profiles/ai-length-v1/js-ts.toml"


def draw():
    data = json.loads(OBSERVATIONS.read_text())
    seen = {c["body"] for c in data["cases"]}
    original = original_key()
    seen.update(c["body"] for c in original["cases"].values())
    rng = random.Random(SEED)
    groups = Counter()
    sample = []
    with Engine() as engine:
        if data["header"] != engine.header:
            raise ValueError("Analyzer mismatch")
        limits = rules(engine.header["policy"])[0]
        for spec in manifest():
            lang = spec["language"]
            if lang not in CHECKS or groups[lang] == 6:
                continue
            pool = holdout(spec, engine, seen)
            for case in pool:
                case["code_lines"] = case["counts"][METRICS.index("code_lines")]
            if sum(added(c, limits, CHECKS) for c in pool) < PER_STRATUM:
                continue
            selected = sample_project(pool, rng, limits, CHECKS)
            if len(selected) != 10:
                raise ValueError("Expected ten cases per project")
            sample.extend(selected)
            groups[lang] += 1
    if groups != dict.fromkeys(CHECKS, 6):
        raise ValueError("Too few projects for the length comparison")
    rng.shuffle(sample)
    return sample


def prepare(check):
    tasks, key = packet_contents(draw())
    record = {
        "study": key["study"],
        "key_sha256": key_digest(key),
        "inputs": {
            p.name: sha(p) for p in (MANIFEST, OBSERVATIONS, BASE / "Cargo.lock")
        },
        "checks": CHECKS,
        "reviewers": REVIEWERS,
        "projects": dict(Counter(c["project"] for c in key["cases"].values())),
    }
    save(REPORT, record, check or REPORT.exists())
    if check:
        replay(key["cases"].values(), manifest(), CHECKS, PROFILE)
    else:
        ROOT.mkdir(parents=True, exist_ok=True)
        (ROOT / "key.json").write_text(json.dumps(key, indent=2) + "\n")
        write_batches(ROOT / "batches.zip", tasks, key)
    return key


def historical(data, lang):
    cases = [c for c in data["cases"] if c["language"] == lang]
    projects = np.array([c["project"] for c in cases])
    y = np.array([c["assessment"] in REQUESTS for c in cases])
    counts = np.array([c["counts"] for c in cases])
    base = (counts > rules(data["header"]["policy"])[0]).any(axis=1)
    metric, limit = CHECKS[lang]
    proposed = base | (counts[:, METRICS.index(metric)] > limit)
    return {
        "default": summarize(y, base),
        "candidate": summarize(y, proposed),
        **uncertainty(projects, y, base, proposed),
    }


def results(key, directory):
    data = json.loads(OBSERVATIONS.read_text())
    result = collect(
        directory,
        key,
        VOTES,
        REPORT,
        reviewers=REVIEWERS,
        languages=CHECKS,
        checks=CHECKS,
        tune=False,
    )
    original = original_key()
    forms = [json.loads(line) for line in ORIGINAL_VOTES.read_text().splitlines()]
    _, _, strict, majority = panel(original, forms)
    result["inputs"][ORIGINAL_VOTES.name] = sha(ORIGINAL_VOTES)
    result["inputs"][PROFILE.name] = sha(PROFILE)
    for lang in CHECKS:
        tasks = {i: c for i, c in original["cases"].items() if c["language"] == lang}
        posthoc = {}
        for label, resolved in [("majority", majority), ("strict", strict)]:
            cases = [
                {**c, "code_lines": c["counts"][METRICS.index("code_lines")]}
                for c in resolved
                if c["language"] == lang
            ]
            posthoc[label] = comparison(
                tasks, cases, lang, data["header"]["policy"], CHECKS
            )
        result["languages"][lang]["original_panel_posthoc"] = posthoc
        result["languages"][lang]["archived_pr_proxy"] = historical(data, lang)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--prepare", action="store_true")
    mode.add_argument("--check", action="store_true")
    mode.add_argument("--collect", type=Path)
    args = parser.parse_args()
    if args.prepare:
        prepare(False)
    else:
        if args.check:
            key = prepare(True)
        else:
            key = json.loads((ROOT / "key.json").read_text())
            if key_digest(key) != json.loads(REPORT.read_text())["key_sha256"]:
                raise ValueError("Length sample changed")
        save(OUTPUT, results(key, args.collect), args.check)

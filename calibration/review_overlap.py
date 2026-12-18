"""Look for distinct reviewers on identical excerpts before PR deduplication."""

import argparse
import json
from collections import Counter, defaultdict

import ai_strict
from ai_review import original_key
from ballot import snippet, task_id
from corpus import BASE, Engine, sha
from language_profiles import LANGUAGES, save
from review import OBSERVATIONS
from review_data import (
    LOCK,
    REQUESTS,
    TABLES,
    candidates,
    inline_reviews,
    match_group,
    read_lock,
    source_path,
    source_url,
    sources,
)

REPORT = BASE / "research/review-overlap.json"


def groups(rows, *fields):
    accounts = defaultdict(set)
    for r in rows:
        accounts[tuple(r[f] for f in fields)].add(r["reviewer"])
    return {
        "groups": len(accounts),
        "multiple_accounts": sum(len(a) > 1 for a in accounts.values()),
    }


def align(rows):
    locked, labels = read_lock(rows)
    sources(rows, locked)
    files = defaultdict(list)
    for row in rows:
        files[source_path(source_url(row))].append(row)
    aligned = []
    lost = Counter()
    with Engine() as engine:
        if engine.header != json.loads(OBSERVATIONS.read_text())["header"]:
            raise ValueError("Changed analyzer or policy")
        for path, group in files.items():
            error, matches = match_group(engine, group, locked[path.name])
            if error:
                lost[error] += len(group)
                continue
            code = path.read_bytes().decode()
            for row, (reason, case) in zip(group, matches, strict=True):
                if reason:
                    lost[reason] += 1
                    continue
                text = snippet(code, case["start"], case["end"])
                aligned.append(
                    {
                        "language": case["language"],
                        "pr": case["pr"],
                        "path": row["path"],
                        "reviewer": row["reviewer"],
                        "item": task_id(case, text),
                        "assessment": labels[row["comment"]],
                    }
                )
    return aligned, dict(lost)


def assess(rows, samples):
    eligible = [r for r in rows if r["assessment"] in REQUESTS | {"approval"}]
    return {
        "aligned_comments": len(rows),
        "same_pr_and_path": groups(rows, "pr", "path", "item"),
        "any_pr": groups(rows, "item"),
        "eligible_comments": len(eligible),
        "eligible_any_pr": groups(eligible, "item"),
        "matching_tasks": {
            name: len(set(tasks).intersection(r["item"] for r in rows))
            for name, tasks in samples.items()
        },
    }


def run():
    strict = json.loads((ai_strict.KIT / "key.json").read_text())
    save(ai_strict.PROTOCOL, ai_strict.freeze(strict), True)
    panels = {"confirmation": original_key(), "strict_ai": strict}
    comments = inline_reviews()
    rows = candidates(comments)
    aligned, lost = align(rows)
    return {
        "inputs": {
            **TABLES,
            LOCK.name: sha(LOCK),
            OBSERVATIONS.name: sha(OBSERVATIONS),
        },
        "studies": {name: key["study"] for name, key in panels.items()},
        "inline_comments": len(comments),
        "same_version": groups(comments, "pr", "path", "sha"),
        "candidates": len(rows),
        "candidate_versions": groups(rows, "pr", "path", "sha"),
        "excluded": lost,
        "languages": {
            lang: assess(
                [r for r in aligned if r["language"] == lang],
                {name: key["cases"] for name, key in panels.items()},
            )
            for lang in LANGUAGES
        },
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    save(REPORT, run(), args.check)

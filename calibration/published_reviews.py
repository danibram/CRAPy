"""Cross-check fixed limits against published method labels and review comments."""

import argparse
import csv
import json
from collections import Counter, defaultdict
from difflib import SequenceMatcher
from pathlib import PureWindowsPath

import numpy as np
from ai_strict import CHECKS, PROFILE
from ai_strict import SOURCES as STRICT_SOURCES
from ai_strict import sources as strict_sources
from confirmation import SOURCES, projects
from corpus import (
    BASE,
    EXT,
    MANIFEST,
    MAX_FILE,
    METRICS,
    Engine,
    manifest,
    members,
    sha,
    snapshot,
    study_lock,
)
from language_profiles import LANGUAGES, save
from review import OBSERVATIONS, rules, summarize, uncertainty
from review_cli import check_cli
from review_data import ROOT, download, enclosing, source_path, source_url, sources

LOCK = BASE / "calibration/published-reviews-lock.json"
REPORT = BASE / "research/published-reviews.json"
CACHE = ROOT / "literature"
LINE = METRICS.index("code_lines")


def annotations(lock):
    CACHE.mkdir(exist_ok=True, parents=True)
    for name, metadata in lock["files"].items():
        path = CACHE / name
        if not path.exists():
            download(metadata["url"], path, 2_000_000, 90)
        if sha(path) != metadata["sha256"]:
            raise ValueError(f"Changed annotation file {name}")
    rows = []
    with (CACHE / "js.csv").open() as stream:
        for r in csv.DictReader(stream):
            rows.append(
                {
                    "language": "javascript",
                    "project": r["PROJECT"],
                    "path": r["FILE"],
                    "first": int(r["START"]),
                    "last": int(r["END"]),
                    "label": int(r["is_long_method"]),
                }
            )
    with (CACHE / "manual.csv").open() as stream:
        for r in csv.DictReader(stream):
            project = r["subject"]
            parts = PureWindowsPath(r["file"]).parts
            index = parts.index("subject_raw") + 1
            if (
                parts[index : index + 2] != (project, project)
                or lock["archives"][project]["version"] != r["tag"]
            ):
                raise ValueError("Unexpected PySmell source")
            rows.append(
                {
                    "language": "python",
                    "project": project,
                    "path": "/".join(parts[index + 2 :]),
                    "first": int(r["lineno"]),
                    "last": None,
                    "label": int(r["manual analysis"]),
                }
            )
    if any(r["label"] not in (0, 1) for r in rows):
        raise ValueError("Expected binary long-method judgments")
    return rows


def comments():
    for record in json.loads((CACHE / "positive.json").read_text()):
        for c in record["comments"]:
            if (
                c.get("is_ai_comment") is not False
                or c["category"] != "Maintainability and Readability"
                or c["side"] != "right"
            ):
                continue
            lang = next((l for l in LANGUAGES if c["path"].endswith(EXT[l])), None)
            if lang:
                yield {
                    "language": lang,
                    "project": record["githubPrUrl"]
                    .split("github.com/")[1]
                    .split("/pull/")[0],
                    "path": c["path"],
                    "first": c["from_line"],
                    "last": c["to_line"],
                    "head": record["target_commit"],
                    "base": record["source_commit"],
                }


def raw(row, revision):
    return {"repo": row["project"], "sha": row[revision], "path": row["path"]}


def get_file(spec, digests):
    path = source_path(source_url(spec))
    if digests[path.name] in {"unavailable", "oversize"}:
        return None
    return path.read_bytes()


def load_files(rows, requests, lock):
    files = defaultdict(set)
    for r in rows:
        files[r["project"]].add(r["path"])
    xeokit = [{**lock["xeokit"], "path": p} for p in files.pop("Xeokit-SDK")]
    remote = [raw(r, rev) for r in requests for rev in ("head", "base")] + xeokit
    digests = sources(remote, lock["sources"])
    if digests != lock["sources"]:
        raise ValueError("Source list changed")
    result = {("Xeokit-SDK", s["path"]): get_file(s, digests) for s in xeokit}
    for r in requests:
        for revision in ("head", "base"):
            result[r["project"], r["path"], r[revision]] = get_file(
                raw(r, revision), digests
            )
    for project, paths in files.items():
        for path, size, read in members(snapshot(lock["archives"][project])):
            if path in paths and size <= MAX_FILE:
                result[project, path] = read()
    return result


def exact(rows, first, last):
    candidates = [r for r in rows if r[0] == first and (last is None or r[1] == last)]
    return candidates[0] if len(candidates) == 1 else None


def changed(before, after, first, last):
    old, new = before.splitlines(), after.splitlines()
    if not 1 <= first <= last <= len(new):
        return False
    return any(
        tag in ("replace", "insert") and j < last and k >= first
        for tag, _, _, j, k in SequenceMatcher(
            None, old, new, autojunk=False
        ).get_opcodes()
    )


def locate(row, files, engine, *, comment):
    path, first, last = row["path"], row["first"], row["last"]
    source = (
        files[row["project"], path, row["head"]]
        if comment
        else files.get((row["project"], path))
    )
    if source is None:
        return "missing_source", None
    if comment:
        before = files[row["project"], path, row["base"]]
        if before is None:
            return "missing_base", None
        if not changed(before, source, first, last):
            return "unchanged_range", None
    try:
        code = source.decode()
    except UnicodeDecodeError:
        return "encoding", None
    result = engine.scan(path, code)
    if "error" in result:
        return "parser", None
    lang = result["language"]
    if ("typescript" if lang == "tsx" else lang) != row["language"]:
        return "other_language", None
    rows = result["rows"]
    if comment:
        match = enclosing(rows, first)
        if match != enclosing(rows, last):
            return "crosses_functions", None
    else:
        match = exact(rows, first, last)
    if not match or not match[2] or not match[3 + LINE]:
        return "no_unique_function", None
    return None, match


def replay(selected, files, policy):
    limits = rules(policy)[0]
    grouped = defaultdict(list)
    for row, (start, end, _, *counts) in selected:
        key = (row["project"], row["path"])
        if "head" in row:
            key += (row["head"],)
        default = bool((counts > limits).any())
        grouped[key].append(
            {
                "language": row["language"],
                "start": start,
                "end": end,
                "counts": counts,
                "code_lines": counts[LINE],
                "default": default,
                "additional": not default and counts[LINE] > 40,
            }
        )
    for key, cases in grouped.items():
        for config in (None, PROFILE):
            check_cli(key[1], files[key], cases, policy, CHECKS, config)


def evaluate(rows, files, engine, previous, *, comment=False, check=False):
    limits = rules(engine.header["policy"])[0]
    excluded = Counter()
    seen = set()
    selected = []
    for row in rows:
        error, match = locate(row, files, engine, comment=comment)
        if error:
            excluded[error] += 1
            continue
        if match[2] in seen:
            excluded["duplicate_body"] += 1
            continue
        seen.add(match[2])
        selected.append((row, match))
    report = {
        "input": len(rows),
        "excluded": dict(excluded),
        "unique_functions": len(selected),
    }
    if not comment:
        report["input_long"] = sum(r["label"] for r in rows)
    if not selected:
        return report
    if check:
        replay(selected, files, engine.header["policy"])
    report["all"] = scores(selected, limits, comment)
    held = [(r, m) for r, m in selected if r["project"].lower() not in previous]
    report["new_projects"] = scores(held, limits, comment) if held else None
    return report


def method_counts(y, flags):
    result = summarize(y, flags)
    result["flagged_not_long"] = result.pop("flagged_approvals")
    result["passed_not_long"] = result.pop("passed_approvals")
    return result


def scores(selected, limits, comment):
    report = {"functions": len(selected)}
    projects = np.array([r["project"] for r, _ in selected])
    counts = np.array([m[3:] for _, m in selected])
    base = (counts > limits).any(axis=1)
    proposed = base | (counts[:, LINE] > 40)
    report.update(
        projects=dict(Counter(projects)),
        default_flags=int(base.sum()),
        limit_40_flags=int(proposed.sum()),
    )
    if comment:
        return report
    y = np.array([r["label"] for r, _ in selected], dtype=bool)
    report["long"] = int(y.sum())
    report["long_projects"] = len(set(projects[y]))
    report["other_projects"] = len(set(projects[~y]))
    if min(report["long_projects"], report["other_projects"]) < 2:
        report["status"] = "insufficient_projects"
        report["flagged_long"] = {
            "default": int(base[y].sum()),
            "limit_40": int(proposed[y].sum()),
        }
        return report
    return {
        **report,
        "default": method_counts(y, base),
        "limit_40": method_counts(y, proposed),
        **uncertainty(projects, y, base, proposed),
    }


def run(check=False):
    lock = json.loads(LOCK.read_text())
    rows = annotations(lock)
    requests = list(comments())
    files = load_files(rows, requests, lock)
    data = json.loads(OBSERVATIONS.read_text())
    previous = {
        r["project"].lower()
        for r in manifest() + projects(data["cases"]) + strict_sources()
    }
    previous.update(c["project"].lower() for c in data["cases"])
    repositories = {name: spec["project"] for name, spec in lock["archives"].items()}
    repositories["Xeokit-SDK"] = lock["xeokit"]["repo"]
    prior_labels = {
        name.lower() for name, repo in repositories.items() if repo.lower() in previous
    }
    with Engine() as engine:
        if engine.header != data["header"]:
            raise ValueError("Changed analyzer or policy")
        return {
            "inputs": {
                p.name: sha(p)
                for p in (
                    LOCK,
                    OBSERVATIONS,
                    MANIFEST,
                    SOURCES,
                    STRICT_SOURCES,
                    PROFILE,
                    study_lock(),
                )
            },
            "long_method": {
                lang: evaluate(
                    [r for r in rows if r["language"] == lang],
                    files,
                    engine,
                    prior_labels,
                    check=check,
                )
                for lang in ("javascript", "python")
            },
            "aacr_human_origin_comments": {
                lang: evaluate(
                    [r for r in requests if r["language"] == lang],
                    files,
                    engine,
                    previous,
                    comment=True,
                    check=check,
                )
                for lang in LANGUAGES
            },
        }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    save(REPORT, run(args.check), args.check)

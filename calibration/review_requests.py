"""Check which independent GoodCodeBench requests trigger the frozen rules."""

import argparse
import json
from collections import Counter

from confirmation import added, projects
from corpus import BASE, GENERATED, METRICS, Engine, manifest, sha
from language_profiles import LANGUAGES, save
from review import OBSERVATIONS, rules
from review_cli import check_cli
from review_data import (
    ROOT,
    anchor,
    download,
    enclosing,
    source_path,
    source_url,
    sources,
)
from review_pairs import RULES

REVISION = "6d12392b9c215def665ff727a44c35d65dd4cf37"
TASK_SHA = "d3d3bec776e62bd17f54bff3eb2f33a9d37c2e36d8c4db81484ccc3bb7b3b3a4"
TASKS = ROOT / "goodcode/tasks.jsonl"
REPORT = BASE / "research/review-requests.json"
STRUCTURAL = {"complexity", "modularity", "duplication"}


def load():
    if not TASKS.exists():
        TASKS.parent.mkdir(exist_ok=True, parents=True)
        url = f"https://huggingface.co/datasets/PeiyangLiu/GoodCodeBench/resolve/{REVISION}/data/tasks.jsonl"
        download(url, TASKS, 1000000, 90)
    if sha(TASKS) != TASK_SHA:
        raise ValueError("Unexpected GoodCodeBench task manifest")
    tasks = []
    for line in TASKS.read_text().splitlines():
        task = json.loads(line)
        if task["inferred_language"].lower() in LANGUAGES:
            tasks.append(
                {
                    "id": task["id"],
                    "repo": task["repo"],
                    "sha": task["start_sha"],
                    "language": task["inferred_language"].lower(),
                    "category": task["category"],
                    **task["locality"],
                }
            )
    if len({t["id"] for t in tasks}) != len(tasks):
        raise ValueError("Duplicate benchmark tasks")
    return tasks


def locate(task, code, engine):
    first, last = task["start_line"], task["line"]
    if not 1 <= first <= last or anchor(task["diff_hunk"] or "", code) != last:
        return "unconfirmed_line", None
    if GENERATED.search(code.encode()[:1024]):
        return "generated", None
    result = engine.scan(task["path"], code)
    if "error" in result:
        return "parser", None
    lang = result["language"]
    if ("typescript" if lang == "tsx" else lang) != task["language"]:
        raise ValueError("Wrong language for reviewed file")
    match = enclosing(result["rows"], last)
    if (
        not match
        or match != enclosing(result["rows"], first)
        or not match[2]
        or not match[3 + METRICS.index("code_lines")]
    ):
        return "no_single_function", None
    return None, match


def summary(rows):
    return {
        "requests": len(rows),
        "default_flags": sum(r["default"] for r in rows),
        "additional_flags": sum(r["additional"] for r in rows),
    }


def run(check=False):
    data = json.loads(OBSERVATIONS.read_text())
    previous = {s["project"].lower() for s in manifest() + projects(data["cases"])}
    previous.update(c["project"] for c in data["cases"])
    tasks = load()
    eligible = [t for t in tasks if t["repo"].lower() not in previous]
    digests = sources(eligible)
    limits = rules(data["header"]["policy"])[0]
    seen = {c["body"] for c in data["cases"]}
    cases = []
    excluded = Counter(previous_project=len(tasks) - len(eligible))
    with Engine(experimental=True) as engine:
        if data["header"] != engine.header:
            raise ValueError("Different analyzer or policy")
        for task in eligible:
            path = source_path(source_url(task))
            if digests[path.name] in {"oversize", "unavailable"}:
                excluded[digests[path.name]] += 1
                continue
            source = path.read_bytes()
            error, match = locate(task, source.decode(), engine)
            if error:
                excluded[error] += 1
                continue
            start, end, body, *values = match
            if body in seen:
                excluded["duplicate_body"] += 1
                continue
            seen.add(body)
            extra = values.pop()
            lang = task["language"]
            case = {"language": lang, "counts": values}
            if lang in RULES:
                metric = RULES[lang][0]
                case[metric] = extra[metric]
            cases.append(
                {
                    **case,
                    "task": task["id"],
                    "category": task["category"],
                    "start": start,
                    "end": end,
                    "first_line": task["start_line"],
                    "line": task["line"],
                    "body": body,
                    "source_sha256": digests[path.name],
                    "default": bool((values > limits).any()),
                    "additional": added(case, limits),
                }
            )
            if check:
                check_cli(task["path"], source, cases[-1:], data["header"]["policy"])
    return {
        "revision": REVISION,
        "task_sha256": TASK_SHA,
        "tasks": len(tasks),
        "excluded": dict(excluded),
        "cases": cases,
        "languages": {
            lang: summary([c for c in cases if c["language"] == lang])
            for lang in LANGUAGES
        },
        "structural_categories": summary(
            [c for c in cases if c["category"] in STRUCTURAL]
        ),
        "all": summary(cases),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    report = run(args.check)
    save(REPORT, report, args.check)
    if args.check:
        print(f"CLI verified {len(report['cases'])} archived requests")

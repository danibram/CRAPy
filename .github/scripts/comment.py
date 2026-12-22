# Purpose: Publish the check result and metric changes on a pull request.
# Invariants: Saved function values follow METRICS order. Incompatible history only skips the comparison.
# Verify: python3 -m unittest discover -s .github/scripts

"""Publish a short report for the PR revision that triggered the check."""

import hashlib
import json
import os
import re
import subprocess
from pathlib import Path
from urllib.parse import quote


def code(text):
    value = " ".join(str(text).split())[:160].replace("`", "'").replace("|", r"\|")
    return f"`{value}`"


METRICS = {
    "crap": "CRAP",
    "line_coverage": "Line coverage",
    "cyclomatic": "Cyclomatic complexity",
    "parameters": "Parameters",
    "identical_branches": "Identical branches",
    "cognitive": "Cognitive complexity",
    "nesting": "Nesting",
    "code_lines": "Code lines",
}
STATE = "<!-- crapy-metrics-v1 "
SNAPSHOT_VERSION = 2


def unique_functions(report, source):
    entries = {}
    for file in report.get("files", []):
        path = file["path"] if source.is_dir() else os.path.relpath(source)
        for f in file["functions"]:
            key = hashlib.sha256(os.fsencode(path + "\0" + f["name"])).hexdigest()[:16]
            entries[key] = None if key in entries else f
    unique = [(k, f) for k, f in entries.items() if f is not None]
    unique.sort(key=lambda pair: pair[1]["verdict"] == "continue")
    return unique


def snapshot(report, source, sha):
    unique = unique_functions(report, source)
    data = {
        "version": SNAPSHOT_VERSION,
        "sha": sha,
        "warnings": len(report["warnings"]) if "warnings" in report else None,
        "cycles": len(report["modules"]["cycles"]) if "modules" in report else None,
        "functions": {
            key: [f.get(field) for field in METRICS] for key, f in unique[:100]
        },
    }
    return data, {
        key: (f["name"], [f.get(field) for field in METRICS]) for key, f in unique
    }


def valid_metrics(values):
    return len(values) == len(METRICS) and all(
        v is None or isinstance(v, (int, float)) for v in values
    )


def valid_snapshot(data):
    if data.get("version") != SNAPSHOT_VERSION:
        return False
    if not re.fullmatch(r"[a-f0-9]{7,64}", data["sha"]):
        return False
    for key in ("warnings", "cycles"):
        count = data[key]
        if count is not None and (type(count) is not int or count < 0):
            return False
    return all(valid_metrics(values) for values in data["functions"].values())


def read_state(body):
    last = body.rsplit("\n", 1)[-1]
    if not last.startswith(STATE) or not last.endswith(" -->"):
        return None, None
    try:
        pair = json.loads(last[len(STATE) : -4])
        if not isinstance(pair, list) or len(pair) != 2:
            return None, None
        for data in pair:
            if data is not None and not valid_snapshot(data):
                return None, None
        return tuple(pair)
    except (ValueError, KeyError, TypeError, AttributeError):
        return None, None


def change(label, before, after):
    def value(number):
        if number is None:
            return "n/a"
        unit = "%" if label == "Line coverage" else ""
        return f"{round(number, 2):g}{unit}"

    old, new = value(before), value(after)
    return f"{label} **{old} → {new}**" if old != new else ""


def comparison(previous, current, names, repo):
    if not previous or previous["sha"] == current["sha"]:
        return []
    changes = []
    for key, old in previous["functions"].items():
        if key not in names:
            continue
        new = names[key]
        metrics = [
            change(label, before, after)
            for label, before, after in zip(METRICS.values(), old, new[1], strict=True)
        ]
        if any(metrics):
            changes.append(
                "- " + code(new[0]) + " · " + " · ".join(filter(None, metrics))
            )
    for field, label in (("warnings", "Warnings"), ("cycles", "Import cycles")):
        old, new = previous[field], current[field]
        if old is not None and new is not None and old != new:
            changes.append("- " + change(label, old, new))
    if not changes:
        return []
    sha = previous["sha"]
    heading = f"### Changes since [{sha[:7]}]({repo}/commit/{sha})"
    return [heading, "", *changes[:10], ""]


def cycle_notice(cycle):
    shown = cycle[:8]
    names = ", ".join(code(path) for path in shown)
    if len(cycle) > len(shown):
        names += f" · {len(cycle)} modules total"
    return "- **Import cycle** " + names


def render(report, source, repo, sha, run, changes=()):
    def link(file, line):
        path = source / file if source.is_dir() else source
        name = os.path.relpath(path)
        if len(quote(name)) > 1500:
            return code(name)
        url = f"{repo}/blob/{sha}/{quote(name, safe='/')}#L{line}"
        return f"[{code(f'{name}:{line}')}]({url})"

    findings = report.get("findings", [])
    warnings = report.get("warnings", [])
    errors = report.get("errors", [])
    cycles = report.get("modules", {}).get("cycles", [])
    verdict = report["verdict"]
    headline = {
        "review": "Needs review",
        "continue": "Passed",
        "unverified": "Could not verify",
    }[verdict]
    lines = [
        f"## CRAPy · {headline}",
        "",
        f"[{sha[:7]}]({repo}/commit/{sha}) · [View check]({run}) · {code(verdict)}",
        "",
    ]
    lines.extend(changes)
    notices = []
    for label, items in (("Review", findings), ("Warning", warnings)):
        for item in items[:10]:
            notices.append(
                f"- **{label}** {code(item['function'])} at {link(item['file'], item['line'])} "
                f"· {code(item['metric'])} **{item['value']:g}** "
                f"· {item['bound']} {item['limit']:g}"
            )
    for error in errors[:10]:
        notices.append(
            f"- **Unverified** {code(error.replace(str(Path.cwd()) + '/', ''))}"
        )
    notices.extend(cycle_notice(cycle) for cycle in cycles[:10])
    count = len(findings) + len(warnings) + len(errors) + len(cycles)
    lines.extend(notices[:10])
    if count > 10:
        lines.append(f"See the full report for {count - 10} more results.")
    if not count:
        lines.append("All checked functions meet the configured limits.")
    if "modules" in report and not cycles:
        lines.append("\nCRAPy found no import cycles.")
    rows = []
    for file in report.get("files", []):
        for f in file["functions"]:
            coverage = f["line_coverage"]
            coverage = "n/a" if coverage is None else f"{coverage:.0f}%"
            risk = "n/a" if f["crap"] is None else f"{f['crap']:.2f}"
            rows.append(
                f"| {code(f['name'])} | {link(file['path'], f['line'])} | {f['cognitive']} | "
                f"{f['cyclomatic']} | {f['parameters']} | {coverage} | {risk} | {code(f['verdict'])} |"
            )
            if len(rows) == 10:
                break
        if len(rows) == 10:
            break
    if rows:
        lines.extend(
            [
                "",
                "| Function | Location | Cognitive | Cyclomatic | Parameters | Lines covered | CRAP | Verdict |",
                "| --- | --- | ---: | ---: | ---: | ---: | ---: | --- |",
                *rows,
            ]
        )
        total = report["summary"]["functions"]
        if total > len(rows):
            lines.append(f"\nShowing the first {len(rows)} of {total} functions.")
    return "\n".join(lines)


def api(endpoint, *options, body=None):
    return subprocess.check_output(
        ["gh", "api", endpoint, *options],
        input=json.dumps({"body": body}) if body else None,
        text=True,
    )


def comment_history(endpoint, scope, marker):
    query = (
        '.[] | select(.user.login == "github-actions[bot]") | '
        f'select(.body | startswith("<!-- crapy:{scope}:")) | [.id,.body] | @json'
    )
    comments = [
        json.loads(line)
        for line in api(endpoint, "--paginate", "--jq", query).splitlines()
    ]
    existing = next(
        ((i, text) for i, text in comments if text.startswith(marker)), None
    )
    return comments, existing


def comparison_baseline(comments, existing, mode, scope, sha):
    previous = None
    if existing:
        saved, baseline = read_state(existing[1])
        if saved:
            previous = baseline if saved["sha"] == sha else saved
    if mode != "per-commit" or previous:
        return previous
    for i, text in reversed(comments):
        if existing and i >= existing[0]:
            continue
        if text.startswith(f"<!-- crapy:{scope}:latest "):
            continue
        return read_state(text)[0]
    return None


def publish(pr, source, report, mode, *, refresh=False):
    slug = os.environ["GITHUB_REPOSITORY"]
    repo = f"{os.environ['GITHUB_SERVER_URL']}/{slug}"
    run = f"{repo}/actions/runs/{os.environ['GITHUB_RUN_ID']}"
    number = pr["number"]
    sha = pr["head"]["sha"]
    root = f"repos/{slug}"

    def stale():
        if mode != "true":
            return False
        if api(f"{root}/pulls/{number}", "--jq", ".head.sha").strip() == sha:
            return False
        print("Skipping the comment because the PR has a newer commit.")
        return True

    if stale():
        return
    scope = hashlib.sha256(os.fsencode(os.path.relpath(source))).hexdigest()[:16]
    key = sha if mode == "per-commit" else "latest"
    marker = f"<!-- crapy:{scope}:{key} -->"
    endpoint = f"{root}/issues/{number}/comments"
    comments, existing = comment_history(endpoint, scope, marker)
    previous = comparison_baseline(comments, existing, mode, scope, sha)
    if existing:
        comment_id, text = existing
        endpoint = f"{root}/issues/comments/{int(comment_id)}"
        if refresh and (original := re.search(r"/actions/runs/([0-9]+)\)", text)):
            run = f"{repo}/actions/runs/{original[1]}"
    elif refresh:
        raise ValueError("No matching bot comment for this demo commit")
    current, names = snapshot(report, source, sha)
    changes = comparison(previous, current, names, repo)
    body = marker + "\n" + render(report, source, repo, sha, run, changes)
    state = json.dumps([current, previous], separators=(",", ":"))
    if len(body) + len(state) < 65000:
        body += f"\n\n{STATE}{state} -->"
    if stale():
        return
    api(
        endpoint, "--method", "PATCH" if existing else "POST", "--input", "-", body=body
    )


if __name__ == "__main__":
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    publish(
        event["pull_request"],
        Path(os.environ["INPUT_PATH"]).absolute(),
        json.loads(Path(os.environ["REPORT"]).read_bytes()),
        os.environ["INPUT_COMMENT"].lower(),
    )

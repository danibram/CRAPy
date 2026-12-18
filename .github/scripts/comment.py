"""Publish a short report for the PR revision that triggered the check."""

import hashlib
import json
import os
import subprocess
from pathlib import Path
from urllib.parse import quote


def code(text):
    value = " ".join(str(text).split())[:160].replace("`", "'").replace("|", r"\|")
    return f"`{value}`"


def render(report, source, repo, sha, run):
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
    for cycle in cycles[:10]:
        notices.append("- **Import cycle** " + " → ".join(code(p) for p in cycle[:8]))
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
                f"| {code(f['name'])} | {link(file['path'], f['line'])} | "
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
                "| Function | Location | Cyclomatic | Parameters | Lines covered | CRAP | Verdict |",
                "| --- | --- | ---: | ---: | ---: | ---: | --- |",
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


def publish(pr, source, report, mode):
    slug = os.environ["GITHUB_REPOSITORY"]
    repo = f"{os.environ['GITHUB_SERVER_URL']}/{slug}"
    run = f"{repo}/actions/runs/{os.environ['GITHUB_RUN_ID']}"
    number = pr["number"]
    sha = pr["head"]["sha"]
    root = f"repos/{slug}"
    if (
        mode == "true"
        and api(f"{root}/pulls/{number}", "--jq", ".head.sha").strip() != sha
    ):
        print("Skipping the comment because the PR has a newer commit.")
        return
    scope = hashlib.sha256(os.fsencode(os.path.relpath(source))).hexdigest()[:16]
    key = sha if mode == "per-commit" else "latest"
    marker = f"<!-- crapy:{scope}:{key} -->"
    body = marker + "\n" + render(report, source, repo, sha, run)
    endpoint = f"{root}/issues/{number}/comments"
    query = (
        '.[] | select(.user.login == "github-actions[bot]") | '
        f'select(.body | startswith("{marker}")) | .id'
    )
    ids = api(endpoint, "--paginate", "--jq", query).splitlines()
    if ids:
        endpoint = f"{root}/issues/comments/{int(ids[0])}"
    api(endpoint, "--method", "PATCH" if ids else "POST", "--input", "-", body=body)


if __name__ == "__main__":
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    publish(
        event["pull_request"],
        Path(os.environ["INPUT_PATH"]).absolute(),
        json.loads(Path(os.environ["REPORT"]).read_bytes()),
        os.environ["INPUT_COMMENT"].lower(),
    )

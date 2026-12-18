"""Render CRAPy JSON as GitHub Actions annotations and a job summary."""

import json
import os
import subprocess
import sys
from pathlib import Path


def escape(value):
    return value.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")


def check():
    enforce = os.environ["INPUT_FAIL_ON_REVIEW"].lower()
    if enforce not in {"true", "false"}:
        raise ValueError("fail-on-review must be true or false")
    source = Path(os.environ["INPUT_PATH"]).absolute()
    folder = Path(os.environ["CRAPY_BIN_DIR"])
    command = [folder / "crapy", source, "--json"]
    context = os.environ.get("INPUT_CONTEXT", "false").lower()
    if context not in {"true", "false"}:
        raise ValueError("context must be true or false")
    if os.environ.get("INPUT_COMMENT", "false").lower() not in {
        "true",
        "false",
        "per-commit",
    }:
        raise ValueError("comment must be true, false or per-commit")
    if context == "true":
        command.append("--context")
    if config := os.environ["INPUT_CONFIG"]:
        command.extend(["--config", Path(config).absolute()])
    for path in os.environ["INPUT_COVERAGE"].splitlines():
        if path.strip():
            command.extend(["--coverage", Path(path.strip()).absolute()])

    output = folder / "report.json"
    with output.open("wb") as stream:
        result = subprocess.run(command, stdout=stream, check=False)
    report = json.loads(output.read_bytes())
    verdict = report["verdict"]
    if result.returncode != {"continue": 0, "review": 1, "unverified": 2}[verdict]:
        raise RuntimeError("CRAPy exit code and report disagree")

    with Path(os.environ["GITHUB_OUTPUT"]).open("a", encoding="utf-8") as f:
        print(f"verdict={verdict}\nreport={output}", file=f)
    findings = report.get("findings", [])
    warnings = report.get("warnings", [])
    errors = report.get("errors", [])
    functions = report.get("summary", {}).get("functions", 0)
    with Path(os.environ["GITHUB_STEP_SUMMARY"]).open("a", encoding="utf-8") as f:
        print(f"### CRAPy · {verdict}\n", file=f)
        print(
            f"Analyzed {functions} functions. Found {len(findings)} violations, "
            f"{len(warnings)} warnings and {len(errors)} errors.",
            file=f,
        )

    level = "error" if enforce == "true" else "warning"
    for items, severity in ((findings, level), (warnings, "warning")):
        for item in items:
            path = source / item["file"] if source.is_dir() else source
            name = escape(os.path.relpath(path)).replace(",", "%2C").replace(":", "%3A")
            print(
                f"::{severity} file={name},line={item['line']}::"
                f"{escape(item['function'])} violates {item['metric']} "
                f"({item['value']:g}, {item['bound']} {item['limit']:g})"
            )
    for error in errors:
        print(f"::error::{escape(error)}")
    if verdict == "review" and enforce == "false":
        return 0
    return result.returncode


if __name__ == "__main__":
    sys.exit(check())

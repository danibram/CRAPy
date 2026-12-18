"""Run one PR example and send its CLI verdict to GitHub Checks."""

import json
import os
import subprocess
import sys
from pathlib import Path

ROOT = "examples/pull-requests"
CASES = {
    "typescript": ["examples/review/shipping.ts"],
    "javascript": [
        f"{ROOT}/discount.js",
        "--coverage",
        f"{ROOT}/discount.info",
        "--config",
        f"{ROOT}/risk.toml",
    ],
    "go": [f"{ROOT}/shipping.go", "--config", "examples/advisory.toml"],
    "python": [f"{ROOT}/invoice.py"],
    "rust": [
        f"{ROOT}/stock.rs",
        "--coverage",
        f"{ROOT}/stock.info",
        "--config",
        f"{ROOT}/risk.toml",
    ],
    "cycle": [f"{ROOT}/modules", "--context"],
}


def analyze(case):
    binary = os.environ.get("CRAPY_BIN", "crapy")
    result = subprocess.run(
        [binary, *CASES[case], "--json"], capture_output=True, text=True, check=False
    )
    if result.returncode not in (0, 1, 2) or not result.stdout:
        raise RuntimeError(result.stderr or "Missing CRAPy report")
    report = json.loads(result.stdout)
    if report["verdict"] != ("continue", "review", "unverified")[result.returncode]:
        raise ValueError("CLI verdict and exit code disagree")
    return report, result.returncode


def summary(report, status):
    lines = [
        f"### CRAPy returned `{report['verdict']}` with exit code {status}",
        "",
        "| Function | Cyclomatic | Cognitive | Parameters | Health | CRAP | Verdict |",
        "| --- | ---: | ---: | ---: | ---: | ---: | --- |",
    ]
    for file in report.get("files", []):
        for f in file["functions"]:
            risk = "n/a" if f["crap"] is None else f"{f['crap']:.2f}"
            lines.append(
                f"| `{f['name']}` | {f['cyclomatic']} | {f['cognitive']} | "
                f"{f['parameters']} | {f['structural_health']:.2f} | {risk} | `{f['verdict']}` |"
            )
    lines.append("")
    for field in ("findings", "warnings"):
        for item in report.get(field, []):
            lines.append(
                f"- {field[:-1].capitalize()} at `{item['file']}:{item['line']}` for "
                f"`{item['metric']}` = {item['value']:g} ({item['bound']} {item['limit']:g})."
            )
    for error in report.get("errors", []):
        lines.append(f"- `{error}`")
    for cycle in report.get("modules", {}).get("cycles", []):
        lines.append(
            "- Import cycle through " + ", ".join(f"`{file}`" for file in cycle) + "."
        )
    return "\n".join(lines).rstrip()


def annotate(case, report):
    source = CASES[case][0]
    for field, level in (("findings", "error"), ("warnings", "warning")):
        for item in report.get(field, []):
            print(
                f"::{level} file={source},line={item['line']}::"
                f"{item['metric']} = {item['value']:g} ({item['bound']} {item['limit']:g})"
            )
    for file in report.get("files", []):
        for f in file["functions"]:
            if f["verdict"] == "unverified":
                print(
                    f"::error file={source},line={f['line']}::Missing required coverage"
                )
    for cycle in report.get("modules", {}).get("cycles", []):
        print("::notice::Import cycle through " + ", ".join(cycle))


if __name__ == "__main__":
    case = sys.argv[1]
    if sys.argv[2:] == ["--inputs"]:
        args = CASES[case]
        print(f"path={args[0]}")
        for key in ("config", "coverage"):
            flag = f"--{key}"
            if flag in args:
                print(f"{key}={args[args.index(flag) + 1]}")
        print("context=" + str("--context" in args).lower())
        sys.exit(0)
    report, status = analyze(case)
    markdown = summary(report, status)
    if "GITHUB_STEP_SUMMARY" in os.environ:
        Path(os.environ["GITHUB_STEP_SUMMARY"]).write_text(markdown + "\n")
        annotate(case, report)
    else:
        print(markdown)
    sys.exit(status)

"""Rebuild both reports on an existing demo without pushing new commits."""

import json
import os
import subprocess
import sys
from pathlib import Path

import comment
import demo


def refresh(number):
    slug = os.environ["GITHUB_REPOSITORY"]
    pr = json.loads(comment.api(f"repos/{slug}/pulls/{number}"))
    head = pr["head"]
    case = head["ref"].removeprefix("codex/demo-")
    if (
        head["repo"]["full_name"] != slug
        or head["ref"] != f"codex/demo-{case}"
        or case not in demo.CASES
        or not any(label["name"] == "demo" for label in pr["labels"])
    ):
        raise ValueError("Expected a demo branch in this repository")
    os.chdir("demo")
    revisions = subprocess.check_output(
        ["git", "rev-parse", "HEAD^", "HEAD"], text=True
    ).splitlines()
    if revisions[-1] != head["sha"]:
        raise ValueError("The demo changed during checkout")
    for sha in revisions:
        subprocess.run(
            ["git", "restore", "--source", sha, "--", "examples"], check=True
        )
        report, status = demo.analyze(case)
        with Path(os.environ["GITHUB_STEP_SUMMARY"]).open("a") as summary:
            print(
                f"## PR #{number} at {sha[:7]}\n",
                demo.summary(report, status),
                sep="\n",
                file=summary,
            )
        comment.publish(
            {"number": number, "head": {"sha": sha}},
            Path(demo.CASES[case][0]).absolute(),
            report,
            "per-commit",
            refresh=True,
        )


if __name__ == "__main__":
    refresh(int(sys.argv[1]))

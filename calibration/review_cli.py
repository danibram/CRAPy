"""Replay frozen function decisions on complete files with the release CLI."""

import json
import subprocess
import tomllib
from pathlib import Path
from tempfile import TemporaryDirectory

from corpus import BASE, METRICS
from review_pairs import RULES


def check_functions(file, cases, policy, checks=RULES, *, apply_candidate=False):
    language = file["language"]
    if language == "tsx":
        language = "typescript"
    available = file["functions"].copy()
    for case in cases:
        where = f"{file['path']}:{case['start']}-{case['end']}"
        matches = [
            fn
            for fn in available
            if (fn["line"], fn["end"]) == (case["start"], case["end"])
            and [fn[m] for m in METRICS] == case["counts"]
        ]
        if language != case["language"] or len(matches) != 1:
            raise ValueError(f"Cannot identify a unique CLI result for {where}")
        fn = matches[0]
        available.remove(fn)
        flag = any(fn[m] > policy[m] for m in METRICS)
        if fn["applied_health_model"] != "crapy-structural-v3-language":
            raise ValueError(f"Missing language profile for {where}")
        additional = False
        if language in checks:
            metric, limit = checks[language]
            source = fn if metric in METRICS else fn["experimental"]
            if source[metric] != case[metric]:
                raise ValueError(f"CLI {metric} differs for {where}")
            additional = not flag and case[metric] > limit
        if additional != case["additional"]:
            raise ValueError(f"Candidate decision differs for {where}")
        expected = "review" if flag or (apply_candidate and additional) else "continue"
        if fn["verdict"] != expected or case.get("default", flag) != flag:
            raise ValueError(f"CLI verdict differs for {where}")


def check_warnings(baseline, advisory, metric, limit, config):
    file = baseline["files"][0]
    if "length_warnings" in config:
        lang = "typescript" if file["language"] == "tsx" else file["language"]
        rule = config["length_warnings"][lang]
        limit = rule["code_lines"]
        minima = {
            key.removeprefix("min_"): n
            for key, n in rule.items()
            if key != "code_lines"
        }
        field = "length_warnings"
    else:
        if config != {"warn": {metric: limit}}:
            raise ValueError("Unexpected warning limits")
        minima = {}
        field = "warn"
    limits = advisory["policy"].pop(field, None)
    warnings = advisory.pop("warnings", [])
    if limits != config[field] or advisory != baseline:
        raise ValueError(f"Warning profile changed analysis for {file['path']}")
    expected = [
        {
            "file": file["path"],
            "function": f["name"],
            "line": f["line"],
            "metric": metric,
            "value": f[metric],
            "limit": limit,
            "bound": "max",
        }
        for f in file["functions"]
        if f["verdict"] == "continue"
        and f[metric] > limit
        and all(f[key] >= n for key, n in minima.items())
    ]
    if warnings != expected:
        raise ValueError(f"CLI warnings differ for {file['path']}")


def check_cli(
    path, source, cases, policy, checks=RULES, config=None, *, warn_config=None
):
    with TemporaryDirectory() as folder:
        local = Path(folder) / Path(path).name
        local.write_bytes(source)
        result = subprocess.run(
            [
                BASE / "target/release/crapy",
                local,
                "--json",
                "--health-model",
                "v3-language",
                *(["--config", config] if config else []),
            ],
            check=False,
            stdout=subprocess.PIPE,
            timeout=60,
        )
        if result.returncode not in (0, 1):
            result.check_returncode()
        report = json.loads(result.stdout)
        if report["errors"] or len(report["files"]) != 1:
            raise ValueError(f"CLI analysis failed for {path}")
        check_functions(
            report["files"][0],
            cases,
            policy,
            checks,
            apply_candidate=config is not None,
        )
        if warn_config:
            trial = subprocess.run(
                [*result.args, "--config", warn_config],
                check=False,
                capture_output=True,
                timeout=60,
            )
            if trial.returncode != result.returncode:
                raise ValueError(f"Warning profile changed exit code for {path}")
            check_warnings(
                report,
                json.loads(trial.stdout),
                *checks[cases[0]["language"]],
                tomllib.loads(Path(warn_config).read_text()),
            )

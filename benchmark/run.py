"""Measure fixed Python fixtures after checking their declared input domains."""

import argparse
import hashlib
import inspect
import json
import math
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

from fixtures import CASES

HERE = Path(__file__).resolve().parent
CLI = HERE.parent / "target/release/crapy"
MODELS = ("v1", "v2", "v3", "v3-language")
EXPERIMENTS = {
    "nesting_area": sum,
    "max_expression_operators": max,
    "local_duplicate_statements": sum,
    "simple_statements": sum,
    "local_reassignments": sum,
    "npath": max,
    "cognitive_density": max,
    "boolean_operators": sum,
    "control_kind_entropy_bits": max,
    "tracked_variables": sum,
    "local_reads": sum,
    "local_dependency_edges": sum,
    "max_variable_lifetime_tokens": max,
    "max_variable_span_tokens": max,
    "max_live_variables": max,
}


def verify(case):
    if not case.inputs:
        raise ValueError(f"{case.name} has no examples")
    for args in case.inputs:
        expected = case.oracle(*args)
        for implementation in (case.before, case.after):
            actual = implementation(*args)
            if type(actual) is not type(expected) or actual != expected:
                raise ValueError(
                    f"{case.name} failed at {implementation.__name__}{args}. Expected {expected!r}, got {actual!r}"
                )


def task(entry):
    functions = {}

    def include(fn):
        if fn.__name__ in functions:
            return
        functions[fn.__name__] = inspect.getsource(fn)
        for _, item in sorted(inspect.getclosurevars(fn).globals.items()):
            if not inspect.isfunction(item) or item.__module__ != entry.__module__:
                raise ValueError("Each benchmark task must be self-contained")
            include(item)

    include(entry)
    return functions


def aggregate(functions):
    health = [f["structural_health"] for f in functions]
    return {
        "worst_health": round(min(health), 6),
        "task_loss": round(math.fsum(100 - h for h in health), 6),
    }


def experimental(functions):
    result = {}
    for metric, combine in EXPERIMENTS.items():
        values = [(f.get("experimental") or {}).get(metric) for f in functions]
        value = None if None in values else combine(values)
        result[metric] = round(value, 6) if isinstance(value, float) else value
    return result


def scan(path, model):
    proc = subprocess.run(
        [CLI, path, "--json", "--health-model", model],
        capture_output=True,
        check=False,
        timeout=30,
    )
    if proc.returncode not in (0, 1):
        raise RuntimeError(
            f"CRAPy failed for {path.name}. {proc.stderr[:500]!r} {proc.stdout[:500]!r}"
        )
    report = json.loads(proc.stdout)
    if (
        report["errors"]
        or report["verdict"] != ("continue", "review")[proc.returncode]
        or report["health_model"] != "crapy-structural-" + model
        or len(report["files"]) != 1
    ):
        raise ValueError("Invalid benchmark scan")
    return report


def measure(path, entry, analyzer):
    functions = task(entry)
    source = "\n\n".join(functions.values())
    path.write_text(source, encoding="utf-8")
    measured = {
        "sha256": hashlib.sha256(source.encode()).hexdigest(),
        "functions": list(functions),
    }
    for model in MODELS:
        report = scan(path, model)
        file = report["files"][0]
        for field, value in [
            ("engine", report["engine"]),
            ("version", report["version"]),
            ("grammar", file["grammar_version"]),
            ("language", file["language"]),
            ("policy", report["policy"]),
        ]:
            if analyzer.setdefault(field, value) != value:
                raise ValueError(f"Analyzer {field} changed during a run")
        rows = file["functions"]
        if sorted(f["name"] for f in rows) != sorted(functions):
            raise ValueError(f"Incomplete function list in {path.name}")
        if model in ("v3", "v3-language") and any(
            f["applied_health_model"] != report["health_model"] for f in rows
        ):
            raise ValueError(f"Missing {model} measurements")
        measured[model] = aggregate(rows)
        if model == "v2":
            measured["experimental"] = experimental(rows)
            for key in ("code_lines", "tokens"):
                measured[key] = sum(f[key] for f in rows)
        if measured.setdefault("verdict", report["verdict"]) != report["verdict"]:
            raise ValueError("The score changed the verdict")
    return measured


def direction(change):
    if abs(change) < 1e-6:
        return "tie"
    return "improve" if change > 0 else "worsen"


def compare(before, after, model):
    return {
        "worst": direction(
            after[model]["worst_health"] - before[model]["worst_health"]
        ),
        "task": direction(before[model]["task_loss"] - after[model]["task_loss"]),
    }


def benchmark():
    for case in CASES:
        verify(case)
    pairs = []
    analyzer = {}
    with TemporaryDirectory() as tmp:
        for case in CASES:
            before = measure(Path(tmp) / "before.py", case.before, analyzer)
            after = measure(Path(tmp) / "after.py", case.after, analyzer)
            pairs.append(
                {
                    "name": case.name,
                    "expected": case.direction,
                    "examples": len(case.inputs),
                    "before": before,
                    "after": after,
                    "observed": {m: compare(before, after, m) for m in MODELS},
                }
            )
    return {
        "analyzer": analyzer,
        "cases": pairs,
        "examples": sum(p["examples"] for p in pairs),
    }


def change(pair, model, key):
    return " → ".join(f"{pair[side][model][key]:.2f}" for side in ("before", "after"))


def markdown(report):
    pairs = report["cases"]
    lines = [
        "# Refactoring benchmark results",
        "",
        (
            "Both implementations matched the oracle on "
            f"{report['examples']:,} input cases across {len(pairs)} Python pairs. "
            "The expected directions are hypotheses. See [the protocol](README.md) for interpretation."
        ),
        "",
        "| Model | Expected change in worst health | Expected change in total loss | Conflicting directions |",
        "| --- | ---: | ---: | ---: |",
    ]

    def matches(model, key):
        return sum(p["observed"][model][key] == p["expected"] for p in pairs)

    for m in MODELS:
        conflicts = sum(
            p["observed"][m]["task"] != p["observed"][m]["worst"] for p in pairs
        )
        lines.append(
            f"| {m} | {matches(m, 'worst')} of {len(pairs)} | {matches(m, 'task')} of {len(pairs)} | {conflicts} |"
        )
    lines += [
        "",
        (
            "Higher worst health and lower total loss count as improvements. Each cell runs from before to after. "
            "An asterisk marks a direction that differs from the hypothesis."
        ),
        "",
        "| Task | Expected | Inputs |"
        + "".join(f" {model} worst | {model} loss |" for model in MODELS),
        "| --- | --- | ---: |" + " ---: | ---: |" * len(MODELS),
    ]
    for p in pairs:
        cells = [p["name"], p["expected"], str(p["examples"])]
        for model in MODELS:
            for label, key in [("worst", "worst_health"), ("task", "task_loss")]:
                mark = "" if p["observed"][model][label] == p["expected"] else " *"
                cells.append(change(p, model, key) + mark)
        lines.append("| " + " | ".join(cells) + " |")
    lines += [
        "",
        "## Experimental measurements",
        "",
        (
            "The table sums nesting area, repeated statements, body lines and tokens across each task. "
            "Expression complexity uses the largest operator count. A missing measurement appears as n/a."
        ),
        "",
        "| Task | Nesting area | Max expression operators | Repeated statements | Body lines | Tokens |",
        "| --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for p in pairs:
        cells = [p["name"]]
        for metric in (
            "nesting_area",
            "max_expression_operators",
            "local_duplicate_statements",
        ):
            values = [p[side]["experimental"][metric] for side in ("before", "after")]
            cells.append("n/a" if None in values else " → ".join(map(str, values)))
        for key in ("code_lines", "tokens"):
            cells.append(" → ".join(str(p[side][key]) for side in ("before", "after")))
        lines.append("| " + " | ".join(cells) + " |")
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--check", action="store_true", help="Fail if either report has changed"
    )
    args = parser.parse_args()
    report = benchmark()
    outputs = {
        "results.json": json.dumps(report, indent=2, sort_keys=True, allow_nan=False)
        + "\n",
        "results.md": markdown(report),
    }
    for name, content in outputs.items():
        path = HERE / name
        if args.check:
            if not path.exists() or path.read_text(encoding="utf-8") != content:
                raise SystemExit(
                    f"Stale {name}. Run python3 benchmark/run.py and review the differences."
                )
        else:
            path.write_text(content, encoding="utf-8")
    print(
        f"{len(report['cases'])} pairs, {report['examples']} examples, {len(MODELS)} models"
    )


if __name__ == "__main__":
    main()

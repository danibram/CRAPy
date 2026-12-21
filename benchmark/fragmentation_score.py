# Purpose: Measure the frozen E2 candidate and both v2 summaries on ten triples.
# Invariants: Each variant includes all reachable helpers. Ties count in neither direction.
# Verify: python3 -m unittest discover -s benchmark -p 'test_fragmentation*.py'

import json
from operator import gt, lt
from pathlib import Path
from tempfile import TemporaryDirectory

import run
from fragmentation import TRIPLES

OUTPUT = Path(__file__).resolve().parents[1] / "research/fragmentation.json"


def cost(functions, entry):
    complexity = sum(f["cognitive"] ** 2 / 20 for f in functions.values())
    overhead = sum(
        1 + max(0, f["parameters"] - 2)
        for name, f in functions.items()
        if name != entry
    )
    return round(complexity + overhead, 6)


def measure(path, entry):
    sources = run.task(entry)
    path.write_text("\n\n".join(sources.values()), encoding="utf-8")
    rows = run.scan(path, "v2")["files"][0]["functions"]
    if sorted(row["name"] for row in rows) != sorted(sources):
        raise ValueError(f"Unexpected function list for {entry.__name__}")
    functions = {
        row["name"]: {"cognitive": row["cognitive"], "parameters": row["parameters"]}
        for row in rows
    }
    v2 = run.aggregate(rows)
    return {
        "entry": entry.__name__,
        "functions": functions,
        "candidate": cost(functions, entry.__name__),
        "v2_task_loss": v2["task_loss"],
        "v2_worst_health": v2["worst_health"],
    }


def summarize(triples, metric, better):
    if len(triples) != 10:
        raise ValueError("The E2 thresholds require ten triples")
    splits = improved = penalized = 0
    for row in triples:
        base = row["base"][metric]
        genuine = row["genuine"][metric]
        splits += better(base, row["trivial"][metric])
        improved += better(genuine, base)
        penalized += better(base, genuine)
    return {
        "trivial_penalized": splits,
        "genuine_improved": improved,
        "genuine_penalized": penalized,
        "passes": splits >= 8 and improved >= 8 and penalized <= 1,
    }


def record():
    with TemporaryDirectory() as tmp:
        path = Path(tmp) / "task.py"
        triples = [
            {
                "name": t.name,
                "base": measure(path, t.base),
                "trivial": measure(path, t.trivial),
                "genuine": measure(path, t.genuine),
            }
            for t in TRIPLES
        ]
    return {
        "triples": triples,
        "results": {
            "candidate": summarize(triples, "candidate", lt),
            "v2_task_loss": summarize(triples, "v2_task_loss", lt),
            "v2_worst_health": summarize(triples, "v2_worst_health", gt),
        },
    }


if __name__ == "__main__":
    report = json.dumps(record(), indent=2, allow_nan=False)
    OUTPUT.write_text(report + "\n", encoding="utf-8")

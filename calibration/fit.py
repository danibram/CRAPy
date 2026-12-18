"""Fit experimental, language-specific policies from CRAPy measurements."""

import json
from collections import Counter, defaultdict

import numpy as np
from corpus import BASE, CACHE, MANIFEST, METRICS, manifest, sha
from scipy.stats import rankdata

PROFILE = "pilot-v1"
SEED = 437
DRAWS = 1000
QUANTILES = [50, 70, 80, 90, 95, 99]
LINE = METRICS.index("code_lines")


def read_project(spec):
    path = CACHE / "rows" / (spec["sha256"] + ".json")
    data = json.loads(path.read_text())
    if (
        data["snapshot"] != spec
        or not data["rows"]
        or data["cargo_lock"] != sha(BASE / "Cargo.lock")
    ):
        raise ValueError(f"Stale or empty measurements for {spec['project']}")
    return data


def prepare(data, exclude, *, metrics=METRICS):
    counts = Counter(data["stats"])
    seen = set()
    rows = []
    for _, _, body, *values in data["rows"]:
        if len(values) != len(metrics) or not body or any(v < 0 for v in values):
            raise ValueError("Invalid measurement")
        if not values[LINE]:
            counts["zero_lines"] += 1
        elif body in exclude:
            counts["training_overlap"] += 1
        elif body in seen:
            counts["duplicate_body"] += 1
        else:
            seen.add(body)
            rows.append(values)
    counts["retained"] = len(rows)
    if not rows:
        raise ValueError("Empty project after filtering")
    return np.array(rows, dtype=np.int64), seen, dict(counts)


def curves(projects, col):
    values = np.unique(np.concatenate([x[:, col] for x in projects]))
    histograms = []
    for x in projects:
        weights = x[:, LINE]
        bins = np.searchsorted(values, x[:, col])
        histograms.append(
            np.bincount(bins, weights=weights, minlength=len(values)) / weights.sum()
        )
    return values, np.asarray(histograms)


def cutoff(values, mass, percentile):
    index = np.searchsorted(np.cumsum(mass), percentile / 100 - 1e-12)
    return int(values[index])


def estimate(projects):
    n = len(projects)
    if n < 2:
        raise ValueError("Need multiple independent training projects")
    rng = np.random.default_rng(SEED)
    multiplicities = rng.multinomial(n, np.full(n, 1 / n), size=DRAWS)
    results = {}
    for i, name in enumerate(METRICS):
        values, h = curves(projects, i)
        dist = h.mean(axis=0)
        quantiles = {f"p{q}": cutoff(values, dist, q) for q in QUANTILES}
        target = 95 if name == "parameters" else 90
        resampled = [
            cutoff(values, h.T @ counts / n, target) for counts in multiplicities
        ]
        interval = np.quantile(resampled, [0.025, 0.975], method="nearest").tolist()
        results[name] = {
            "quantiles": quantiles,
            "target": target,
            "bootstrap_95": interval,
            "limit": quantiles[f"p{target}"],
        }
    return results


def correlations(train):
    values = np.concatenate(train)
    ranks = rankdata(values, axis=0)
    active = np.ptp(ranks, axis=0) > 0
    if active.sum() < 2:
        return {}
    matrix = np.corrcoef(ranks[:, active], rowvar=False)
    names = np.array(METRICS)[active]
    return {
        f"{a},{b}": round(float(matrix[i, j]), 4)
        for i, a in enumerate(names)
        for j, b in enumerate(names)
        if i < j
    }


def alerts(x, policy):
    flags = (x > [policy[key] for key in METRICS]).any(axis=1)
    return {
        "functions": int(flags.sum()),
        "fraction": round(float(flags.mean()), 6),
        "line_fraction": round(float(x[flags, LINE].sum() / x[:, LINE].sum()), 6),
    }


def fit_language(specs, header):
    rows = {}
    stats = {}
    versions = set()
    train_hashes = set()
    for split in ("train", "holdout"):
        for spec in (s for s in specs if s["split"] == split):
            data = read_project(spec)
            if data["header"] != header:
                raise ValueError("Mixed versions or default policies")
            versions.update(map(tuple, data["versions"]))
            x, bodies, counts = prepare(
                data, train_hashes if split == "holdout" else set()
            )
            if split == "train":
                train_hashes.update(bodies)
            key = spec["project"]
            rows[key] = x
            stats[key] = dict(split=split, **counts)
    if len({v[0] for v in versions}) != 1:
        raise ValueError("Mixed engines")
    train = [x for key, x in rows.items() if stats[key]["split"] == "train"]
    metrics = estimate(train)
    candidate = {name: metric["limit"] for name, metric in metrics.items()}
    for key, x in rows.items():
        stats[key].update(
            default=alerts(x, header["policy"]), candidate=alerts(x, candidate)
        )
    splits = {}
    for split in ("train", "holdout"):
        totals = [s for s in stats.values() if s["split"] == split]
        if not totals:
            raise ValueError(f"Missing split {split}")
        splits[split] = {
            "projects": len(totals),
            "functions": sum(s["retained"] for s in totals),
        }
        for mode in ("default", "candidate"):
            splits[split][mode] = {
                field: round(float(np.mean([s[mode][field] for s in totals])), 6)
                for field in ("fraction", "line_fraction")
            }
    return {
        "versions": sorted(versions),
        "policy": candidate,
        "measurements": metrics,
        "projects": stats,
        "splits": splits,
        "spearman": correlations(train),
    }


def fit():
    grouped = defaultdict(list)
    for row in manifest():
        grouped[row["language"]].append(row)
    header = read_project(next(iter(grouped.values()))[0])["header"]
    languages = {lang: fit_language(specs, header) for lang, specs in grouped.items()}
    if len({v[0] for info in languages.values() for v in info["versions"]}) != 1:
        raise ValueError("Mixed engines across languages")
    return {
        "profile": PROFILE,
        "header": header,
        "manifest_sha256": sha(MANIFEST),
        "cargo_lock_sha256": sha(BASE / "Cargo.lock"),
        "bootstrap_draws": DRAWS,
        "seed": SEED,
        "languages": languages,
    }


def write(result):
    folder = BASE / "profiles" / PROFILE
    folder.mkdir(parents=True, exist_ok=True)
    for lang, info in result["languages"].items():
        text = f"# Experimental {lang} limits from {PROFILE}. See research/methodology.md.\n"
        text += f"# Corpus SHA-256 {result['manifest_sha256']}\n"
        text += "".join(f"{key} = {value}\n" for key, value in info["policy"].items())
        (folder / f"{lang}.toml").write_text(text)
        print(lang, info["policy"], info["splits"]["holdout"])
    path = BASE / "research" / "threshold-results.json"
    path.write_text(
        json.dumps(result, indent=2, sort_keys=True, allow_nan=False) + "\n"
    )


if __name__ == "__main__":
    write(fit())

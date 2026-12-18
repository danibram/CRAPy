"""Cross-check the archived decisions with two nonnegative logistic models."""

import argparse
import json

import numpy as np
from corpus import BASE, METRICS, sha
from language_profiles import LANGUAGES, save
from review import OBSERVATIONS, rules, summarize, uncertainty
from review_data import REQUESTS
from review_signals import MEASUREMENTS, RESULT, folds
from scales_v3 import EXTRA
from scipy.optimize import minimize
from scipy.special import expit

OUTPUT = BASE / "research/review-models.json"
PENALTY = 0.02


def fit(x, y):
    if not y.any() or y.all():
        raise ValueError("Both decisions required")
    weight = np.where(y, 0.5 / y.sum(), 0.5 / (~y).sum())

    def loss(params):
        coefficients = params[1:]
        score = x @ coefficients + params[0]
        residual = weight * (expit(score) - y)
        cost = weight @ (np.logaddexp(0, score) - y * score)
        gradient = np.r_[residual.sum(), x.T @ residual + 2 * PENALTY * coefficients]
        return cost + PENALTY * (coefficients @ coefficients), gradient

    result = minimize(
        loss,
        np.zeros(x.shape[1] + 1),
        jac=True,
        method="L-BFGS-B",
        bounds=[(None, None)] + [(0, None)] * x.shape[1],
    )
    if not result.success:
        raise ValueError(result.message)
    return result.x


def study():
    inputs = json.loads(RESULT.read_text())["inputs"]
    for path in (OBSERVATIONS, MEASUREMENTS):
        if sha(path) != inputs[path.name]:
            raise ValueError("Review samples differ")
    data = json.loads(OBSERVATIONS.read_text())
    extra = json.loads(MEASUREMENTS.read_text())
    cases = data["cases"]
    projects = np.array([c["project"] for c in cases])
    reviewers = np.array([row[1] for row in extra["rows"]])
    languages = np.array([c["language"] for c in cases])
    y = np.array([c["assessment"] in REQUESTS for c in cases])
    values = np.array(
        [c["counts"] + row[2:] for c, row in zip(cases, extra["rows"], strict=True)]
    )
    base = (values[:, : len(METRICS)] > rules(data["header"]["policy"])[0]).any(axis=1)
    x = np.log1p(values)
    predictions = {name: np.zeros_like(y) for name in ("shared", "per_language")}
    for train, test in folds(projects, reviewers):
        model = fit(x[train], y[train])
        predictions["shared"][test] = x[test] @ model[1:] + model[0] > 0
        for lang in sorted(set(languages[test])):
            keep = train & (languages == lang)
            held = test & (languages == lang)
            local = fit(x[keep], y[keep])
            predictions["per_language"][held] = x[held] @ local[1:] + local[0] > 0
    results = {}
    for lang in LANGUAGES:
        idx = languages == lang
        results[lang] = {
            "default": summarize(y[idx], base[idx]),
            **{
                name: {
                    **summarize(y[idx], flag[idx]),
                    **uncertainty(projects[idx], y[idx], base[idx], flag[idx]),
                }
                for name, flag in predictions.items()
            },
        }
    return {
        "inputs": {p.name: sha(p) for p in (OBSERVATIONS, MEASUREMENTS)},
        "penalty": PENALTY,
        "metrics": list(METRICS + EXTRA),
        "languages": results,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    save(OUTPUT, study(), parser.parse_args().check)

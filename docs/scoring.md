# Structural health v2

The CLI and Rust library select `crapy-structural-v2` by default. See [experimental v3](scoring-v3.md) for the five-dimension alternative. The analyzer computes three outputs from the same measurements.

| Output | Scope | What it tells you | Changes exit code |
| --- | --- | --- | --- |
| `structural_health` | One function | How much structure the function contains on seven fixed scales | No |
| `estimates` | C# method or Java file | How a fitted model rates one specific concern | No |
| `verdict` and `findings` | Individual function and entire scan | Whether the supplied policy permits continuing | Yes |

## Read a result

Run the [C# example](../examples/Review.cs) after [building CRAPy](../README.md#run-it).

```sh
./target/release/crapy examples/Review.cs --explain
./target/release/crapy examples/Review.cs --health-model v1 --functions
```

`EstimateDays` meets every default limit. Both runs return `continue`. V1 gives it 100. V2 gives it 63.55. Its three parameters account for 7.82 points of the total loss, followed by cyclomatic complexity at 6.25. Its separate long-method severity estimate is 0.1982 on a scale from 0 to 1. This number is a predicted rating, not a probability that refactoring is required.

Setting `parameters = 2` in a policy changes the verdict to `review`. V2 still reports 63.55 and the same severity estimate. To decide whether to proceed, Devflow should use the exit code and inspect the findings. A passing result cannot verify that the implementation is correct.

## Calculate a function score

[The exporter](../calibration/export_models.py) takes the median of the six training-language p90 values in the [benchmark](../research/threshold-results.json) for each metric. The underlying distributions weight code lines within projects and give each training project equal influence. All six p90 values for identical branches were zero, so we use one occurrence as the smallest measurable reference. We chose the transformation and equal influence at each reference as design decisions. The corpus determines the scales. Reviewers did not assign universal importance weights.

| Metric | Baseline | Reference |
| --- | ---: | ---: |
| Cyclomatic complexity | 1 | 20.5 |
| Cognitive complexity | 0 | 30 |
| Parameters | 0 | 4 |
| Body lines | 1 | 90.5 |
| Nesting | 0 | 4 |
| Maximum boolean operators | 0 | 2 |
| Identical branches | 0 | 1 |

A straight-line function starts with one path and can fit on one line. Those two baseline counts cost nothing. For each of the seven measurements, compute its normalized value and then the function score.

```text
extra[i] = max(0, measurement[i] - baseline[i])
term[i]  = log1p(extra[i]) / log1p(reference[i] - baseline[i])
factor   = 100 / (7 + sum(term))
health   = 7 × factor
loss[i]  = term[i] × factor
```

The logarithm gives smaller incremental penalties as a count grows. The score starts at 100 and approaches zero. Moving a metric past its reference continues to lower the score. If all seven terms equal one, health is 50. This midpoint has no special meaning for a review decision.

The positive losses in `health_points_lost` sum to 100 minus health, up to floating-point rounding. They describe the current score. Changing one measurement also changes the shared denominator, so its listed loss is not a forecast of the points a particular edit will regain. The text view rounds scores to two decimals. JSON retains numerical precision and omits empty lists.

Every language uses the same fixed references. The runtime reads no corpus, Git data or project statistics. Grammar differences and correlations between complexity measurements limit comparisons across languages. Only six languages contributed reference distributions.

## Interpret the experimental estimates

The [human calibration study](../research/human-calibration.md) grouped evaluation by project. We selected three outcomes with clearly defined scopes. We refit each regression without identical branches because only one observation in each relevant dataset contained that signal. The structural score and policy still check identical branches.

| JSON location | Model ID | Training unit | Mean absolute error vs lines alone |
| --- | --- | --- | --- |
| `files[].functions[].estimates` | `priority.long_method_priority.v1` | 2,495 C# methods | 0.0933 vs 0.1087 |
| `files[].estimates` | `maintainability.maintenance_difficulty.v1` | 292 Java files | 0.1549 vs 0.1868 |
| `files[].estimates` | `maintainability.split_class.v1` | 292 Java files | 0.1475 vs 0.1749 |

Higher values indicate greater predicted difficulty or stronger priority. The errors refer to the training procedure evaluated on held-out projects. The bundled coefficients use the full sample. Each estimate reports its own model ID, intercept, positive contributions and final value. Rust computes the following with the [embedded coefficients](../profiles/models-v2.json).

```text
contribution[i] = slope[i] × log1p(count[i])
value = clamp(intercept + sum(contribution), 0, 1)
```

For C#, counts come from one measured function. For Java, sum each measurement over every recognized function in the file before applying the logarithm. A file with no functions gets no estimate. Java files with several classes or nested types still get one file-level estimate. Treat this as an approximation because the study evaluated class files. Changing another method can change the Java file estimate while leaving the first method's score intact.

We omit a general comprehension predictor. The sample contained 50 methods and the uncapped model beat counting lines on only five of ten projects. No study here tested a general decision to block a generated function. The [dataset catalogue](../research/human-datasets.md) describes the sampling limitations.

## Compare v1 and v2

[The comparison script](../calibration/check_v2.py) ranks methods directly using the fixed structural loss, or body lines alone. It never fits a mapping to the target. [Results](../research/structural-v2-results.json) describe the same samples that informed the design, so they are exploratory.

| Question | Measure | V1 | V2 | Body lines |
| --- | --- | ---: | ---: | ---: |
| Which of 397 Java methods did MLCQ reviewers consider too long? | Pooled average precision | 0.7811 | 0.9327 | 0.9786 |
| Which of 2,495 C# methods had high or critical long-method severity? | Mean average precision across seven eligible projects | 0.5774 | 0.6355 | 0.7773 |
| Which of 50 Java methods led to more verification errors? | Spearman correlation with difficulty | -0.0372 | 0.3438 | -0.0486 |

Higher values indicate better ranking within a row. The C# comparison omits one project with no positive examples. The separate C# severity predictor reached 0.8063 mean average precision in project-held-out evaluation. Its target is narrower than general structural health. None of the 224 high-priority C# methods scored 100 under v2, compared with 66 under v1. The default verdicts for those 66 methods still permit continuing. A lower score by itself never triggers a review.

On a local Devflow scan of 490 functions, the number scoring 100 fell from 460 to four. Both runs flagged the same 30 functions and produced the same 56 findings. Greater separation alone does not establish better decisions.

## Compatibility and reproduction

Use `--health-model v1` for the previous integer scores and JSON fields. In Rust, call `analyze_with_model(root, policy, coverage, HealthModel::V1)`. The type of `Function::structural_health` is now `f64`. Keep `health_model` with stored scores and separate the two series in dashboards. Existing TOML files and exit codes retain their meanings.

The published calibration and comparison results come from CRAPy 0.2.1. CRAPy 1.0 measures some functions differently, even with the study's original limits. Run these commands from the repository root to reproduce the results in a separate worktree using the checked-in reports.

```sh
git worktree add --detach ../crapy-study-v2 v0.2.1
cd ../crapy-study-v2
P=target/calibration/env/bin/python
uv venv --python 3.13 target/calibration/env
uv pip install --python "$P" -r calibration/requirements.txt
"$P" calibration/export_models.py
cargo build --release --locked
cargo build --release --locked --example measure
"$P" calibration/check_v2.py
git diff --exit-code -- profiles/models-v2.json research/structural-v2-results.json
"$P" -m unittest discover -s calibration -v
cargo test --locked
```

To regenerate the input reports, follow the [benchmark](../research/methodology.md#reproduce-both-experiments) and [human calibration](../research/human-calibration.md#reproduce-the-results) instructions in the same worktree and Python environment before running the export.

The export records source report hashes and checks that each selected model improves on body lines by mean absolute error. Rebuild after exporting because Rust embeds the file at compile time. The comparison downloads the pinned human datasets and MLCQ source files if the local cache is empty. [Parity tests](../calibration/test_scoring.py) compare Rust scores, file aggregation and individual terms against Python. Review any change to the scales, terms, coefficients or prediction scope and give changed models new IDs.

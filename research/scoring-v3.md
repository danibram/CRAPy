# Should v3 replace v2?

Keep v2 as the default. [V3](../docs/scoring-v3.md) handled two formatting controls that fooled v2 and agreed better with Java long-method labels. Its agreement with actual comprehension errors fell. The C# result depends on how much weight each project receives. A [follow-up study](objectives.md) estimates separate weights for each outcome.

The [external validation study](external-validation.md) tests fixed scores against separate TypeScript, JavaScript, Python, Go and Rust samples. Its [source catalogue](external-sources.md) explains the available human judgments.

## What people judged

We replayed the [human samples](human-calibration.md) and [MLCQ selection](methodology.md) with both scores fixed. [The complete results](structural-v3-results.json) include each dimension in isolation. For ranking, we use structural loss, or 100 minus health. Higher loss should correspond to higher difficulty or priority. The body-line column uses raw line counts.

| Method outcome | Methods | Measure | Body lines | V2 | V3 |
| --- | ---: | --- | ---: | ---: | ---: |
| Java verification error | 50 | Spearman correlation | -0.049 | 0.344 | 0.237 |
| Java self-reported difficulty | 50 | Spearman correlation | -0.039 | 0.189 | 0.223 |
| Java MLCQ long method | 397 | Average precision | 0.979 | 0.933 | 0.945 |
| C# high or critical priority | 2,495 | Average precision, pooled | 0.611 | 0.646 | 0.630 |
| C# high or critical priority | 2,495 | Mean project average precision | 0.777 | 0.635 | 0.640 |

The Java comprehension sample covers ten projects. Participants answered questions and reported whether they understood each method. Verification error includes unanswered questions. The two outcomes move in opposite directions between versions. Control flow alone reaches 0.345 on verification error, compared with -0.097 for the statement-based size dimension.

MLCQ includes 234 positive methods from a sample spanning 193 repositories. The C# priority study includes 224 positives across eight projects. Severity levels two and three count as positive. Pooling ranks all methods together. The project mean gives each of the seven projects with both classes one vote. A change of 0.005 on that mean gives little reason to switch. Counting lines remains a strong baseline when reviewers judge length.

### Java file ratings

We summed function losses within each of 292 files across five projects for this analysis only. Each file contributes one expert rating per outcome. The control columns use function count and summed function body lines. All values are pooled Spearman correlations.

| Expert judgment | Functions | Body lines | V2 sum | V3 sum |
| --- | ---: | ---: | ---: | ---: |
| Maintenance difficulty | 0.517 | 0.742 | 0.655 | 0.716 |
| Perceived difficulty understanding the file | 0.451 | 0.671 | 0.592 | 0.646 |
| Need to split the class | 0.521 | 0.731 | 0.643 | 0.693 |

V3 gains on all three file judgments. Summed body lines still lead in all three. Larger files have more opportunities to accumulate losses. This comparison does not validate any function-level maintenance estimate. The existing Java predictors use a separate regression on file totals.

## Refactorings and a Devflow scan

Both sides of the [16 Python pairs](../benchmark/results.md) passed their oracles on 1,982 inputs per side. V3 matched 13 expected directions by lowest health and 14 by total loss. V2 matched 10 and 11. The three gains came from wrapping an expression, packing statements and naming an intermediate expression. The last gain was only 0.22 points. Flattening a loop still moved both summaries against the hypothesis. Helper extraction and fragmentation still expose disagreements between the two summaries.

We also ran the three versions on a local Devflow `src` snapshot. V2 and v3 each measured 490 functions, flagged 30, reported the same 56 findings and exited with code 1. All 490 functions used v3 when requested. After removing score fields, score distributions and model identifiers, the JSON reports agreed. The v1 and v2 reports also matched the saved outputs from before the change byte for byte. This local compatibility check depends on the checkout. It provides no independent quality labels.

## Reference data and limitations

[The calibration script](../calibration/scales_v3.py) remeasured the 72 training projects in the [locked corpus](../calibration/corpus.tsv). It excluded all 18 holdout projects. The sample covers Go, Java, JavaScript, Python, Rust and TypeScript. We parsed 26,799 files, skipped 471 generated files and two oversized files, and rejected 25. Removing 145 zero-line functions and 49,288 repeated bodies within projects left 294,693 functions.

For each metric, we weight observations by body lines within each project, average project distributions within a language and take the 90th percentile. We take the median of those six percentiles, with a minimum reference one above baseline. The [reference report](v3-scales.json) records per-project counts, all percentiles and input hashes. The seven original metrics reproduced the v2 percentiles. V3 retains six of the original scales and replaces body lines with statement count for size.

These references describe observed counts. They do not establish desirable limits. C, C++ and C# share the same scales despite their absence from the reference corpus. The original human comparisons on this page cover Java and C#. We examined these same studies and authored the Python examples before choosing the dimensions. No comparison here is an independent confirmation of the design. Before changing the default, freeze a candidate and evaluate it on fresh comprehension tasks and reviewer-rated refactorings, with projects kept separate.

## Reproduce the results

The results on this page come from CRAPy 0.2.1. CRAPy 1.0 measures some functions differently, even with the study's original limits. Start at the repository root and run the comparison in a separate worktree with Python 3.13, uv, curl and the pinned Rust toolchain.

The first run downloads pinned archives into `target/calibration`. The scripts check their hashes and parse the source without running it. The scale command rewrites the reference report and profile. Rebuild the binaries after any profile change.

```sh
git worktree add --detach ../crapy-study-v3 v0.2.1
cd ../crapy-study-v3
P=target/calibration/env/bin/python
test -x "$P" || uv venv --python 3.13 target/calibration/env
uv pip install --python "$P" -r calibration/requirements.txt
cargo build --release --locked --example measure
"$P" calibration/scales_v3.py
cargo build --release --locked --example measure --bin crapy
"$P" calibration/check_v3.py --check
"$P" -m unittest discover -s calibration
"$P" benchmark/run.py --check
"$P" -m unittest discover -s benchmark
cargo test --locked
```

[The evaluator](../calibration/check_v3.py) verifies the earlier v2 method results before reporting v3. Omit `--check` to regenerate the human comparison. [The parity test](../calibration/test_v3.py) compares offline calculations with the release CLI, including repeated statements and identical branches.

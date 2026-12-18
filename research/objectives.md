# Calibrating weights for each review question

The strongest gain came from estimating whether a Java file needs splitting. Adding five v3 dimensions to six raw counts reduced mean absolute error from 0.1475 to 0.1262, a 14.5% reduction. Four of five projects improved. The same approach increased error on both measures of Java method comprehension.

CRAPy now offers three [experimental Java file estimates](../docs/scoring-v3.md#java-file-estimates) under v3. We kept the default score, existing predictors and review limits unchanged. We have no evidence here for applying the file models to an individual method or another language.

The [external validation study](external-validation.md) tests fixed scores against separate TypeScript, JavaScript, Python, Go and Rust samples. Its [source catalogue](external-sources.md) explains the available human judgments.

## Results on unseen projects

Each number is a mean absolute error on a 0 to 1 scale. Lower is better. Each held-out project contributes equally. The [full results](objective-results.json) include errors by project, ranking statistics, nonzero coefficient counts across fits and the final weights.

| Human judgment | Units | Lines | V2 | V3 | Six counts | Five dimensions | Combined |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Java method verification error | 50 | 0.1392 | 0.1337 | 0.1396 | 0.1311 | 0.1395 | 0.1381 |
| Java method self-reported difficulty | 50 | 0.1545 | 0.1513 | 0.1522 | 0.1541 | 0.1593 | 0.1654 |
| Java file maintenance difficulty | 292 | 0.1868 | 0.1974 | 0.1679 | 0.1549 | 0.1506 | 0.1450 |
| Java file perceived difficulty | 292 | 0.1912 | 0.2052 | 0.1810 | 0.1540 | 0.1658 | 0.1490 |
| Java file needs splitting | 292 | 0.1749 | 0.1874 | 0.1581 | 0.1475 | 0.1269 | 0.1262 |
| C# long-method severity | 2,495 | 0.1087 | 0.1206 | 0.1109 | 0.0933 | 0.1123 | 0.0915 |
| Java MLCQ long-method vote | 397 | 0.2293 | 0.2769 | 0.2599 | 0.2247 | 0.2595 | 0.2256 |

The V2 and V3 columns fit a separate mapping from structural loss to each human judgment. The [previous comparison](scoring-v3.md) ranked observations using fixed scores directly. Its correlations and average precision answer a different question.

### Which gains travel across projects?

The table compares the combined model with the six counts behind the earlier predictors. Negative differences favor the combined model. The intervals resample paired project differences 5,000 times with seed 437. They describe sensitivity to the projects in this sample. Training sets overlap and the Java file study contains just five independent projects.

| Java file judgment | Projects improved | Change in mean error | Central 95% of resampled differences |
| --- | ---: | ---: | ---: |
| Maintenance difficulty | 4 of 5 | -0.0099 | -0.0184 to -0.0014 |
| Perceived difficulty | 5 of 5 | -0.0050 | -0.0069 to -0.0038 |
| Need to split | 4 of 5 | -0.0213 | -0.0322 to -0.0074 |

JSweet got worse on maintenance and splitting. The largest improvement on splitting came from Art of Illusion. Duplication received positive weight in all five training folds for each file judgment. Local data received positive weight in four of five. Correlated inputs can share or exchange weight, so coefficients cannot establish that editing one construct will improve a human rating.

### Why method estimates stayed unchanged

- On the 50 Java comprehension methods, combined error rose by 5.3% for verification and 7.3% for self-reported difficulty relative to six counts. Mean verification error from predicting the training average alone was 0.1392. This leaves little evidence for a new predictor.
- On C# severity the combined model reduced error by 0.0018. Most of the gain came from osu. The paired interval ran from -0.0055 to +0.0009. Average precision for high or critical priority fell from 0.8063 to 0.7820 across the seven projects with both classes.
- On MLCQ, combined error rose by 0.0009. Pooled average precision reached 0.9801, close to the fitted line baseline at 0.9786. These majority votes concern method length only.

## Fitting protocol

[The evaluator](../calibration/objectives.py) reuses the [human cohorts](human-calibration.md) and [MLCQ sample](methodology.md). Each method or file supplies one observation per outcome. The same 50 methods and 292 files each have several outcomes. File labels stay at file scope.

1. Hold out a whole project, including every file and method from it. Repeat for all 10 Java comprehension projects, five Java file projects, eight C# projects and 193 MLCQ repositories within their respective studies.
2. Use [the existing nonnegative ridge fit](../calibration/weights.py) with strength 0.01. Compute means and scales only on training observations. Each training observation has equal weight. Each target has its own intercept and slopes. Clip predictions to the range from zero to one.
3. Compute each project's mean absolute error on its held-out observations. Average the project errors. The C# average precision calculation uses severity levels two and three as positive. MLCQ uses the majority label. Pooled ranking statistics combine predictions from different fits, so differences between project means can affect them.
4. Refit each candidate on all its observations to record coefficients for future use. The error tables use only held-out predictions. We selected the three Java file outcomes after seeing these comparisons. A fresh study is needed to evaluate that selection independently.

The line baseline uses body lines. The six counts are cyclomatic complexity, cognitive complexity, parameter count, body lines, nesting and maximum boolean operators. For each count we sum over the observed unit and apply `log1p`. The [five dimensions](../docs/scoring-v3.md) each use their own loss fraction, computed as `1 - dimension_health / 100`. A method uses that fraction directly. A file sums fractions over its functions and applies `log1p` to each sum. V2 and V3 use this same rule on overall loss. The combined fit uses all six counts and five dimensions.

For Java files, the [exporter](../calibration/export_objectives.py) checks the source hashes, scope, coefficient names and improvement over the four reference predictors before writing [the profile](../profiles/java-objectives.json). The profile records coefficients to nine decimal places. The analyzer reads these constants at compile time. Calibration never runs during an ordinary scan.

## Reproduce the comparison

Follow the [v3 setup](scoring-v3.md#reproduce-the-results) for Python and Rust. Run these commands from the CRAPy root.

```sh
P=target/calibration/env/bin/python
cargo build --locked --release --example measure --bin crapy
"$P" calibration/objectives.py --check
"$P" calibration/check_objectives.py
"$P" -m unittest discover -s calibration
cargo test --locked
```

[The replay](../calibration/check_objectives.py) compares the release CLI and Python on all 292 retained Java files. All 876 predictions agreed within an absolute tolerance of 0.0000000001. This checks implementation parity. The held-out study above measures prediction error.

To refresh the artifacts, run `calibration/objectives.py` without `--check`, then `calibration/export_objectives.py` with the same Python environment. Review the results, rebuild the binaries and repeat the checks. The [tests](../calibration/test_objectives.py) cover project isolation, file scope, input hashes, the old baseline and each contribution to an example prediction.

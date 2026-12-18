# Which measurements add predictive value?

Counting simple statements was the most consistent addition for C# long-method severity. The selection procedure chose it in every training split and reduced error on six of eight held-out projects. Java class ratings benefited less consistently. None of the additions improved held-out comprehension error after selection.

The [complete report](candidate-results.json) includes counts, missing data, project-level changes and the chosen feature for every outer split. The [metric definitions](../docs/experimental.md) specify what the analyzer can measure. V2 remains the default. The [v3 comparison](scoring-v3.md) tests five of these measurements together. The policy controls the verdict under every model.

## Human evaluation

We reused the [pinned human evaluations](human-datasets.md) and [sampling rules](human-calibration.md). Each row below is a separate outcome. The baseline uses the seven uncapped measurements transformed with `log1p` and a nonnegative ridge regression. This is the research baseline from the earlier study. Its predictions differ from the displayed 0 to 100 structural score.

Mean absolute error ranges from zero to one. Lower values are better. Each project has the same influence on the final average. The last column tests replacing the body-line feature with simple statements while keeping the other six features.

| Human judgment | Units | Projects | Baseline | Nested selection | Projects improved | Replace lines |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Java method verification error | 50 | 10 | 0.13111 | 0.13111 | 0 | 0.13111 |
| Java file maintenance difficulty | 292 | 5 | 0.15492 | 0.15078 | 3 | 0.15577 |
| Java file needs splitting | 292 | 5 | 0.14722 | 0.13609 | 3 | 0.14831 |
| C# long-method severity | 2,495 | 8 | 0.09331 | 0.08908 | 6 | 0.09346 |

The C# result depends partly on osu, where absolute error fell by 0.02304. MonoGame and ShopifySharp got worse. For Java files the procedure chose local dependencies, repeated statements or reassignments depending on the training projects. Diary Management and JSweet got worse on both file outcomes. These results do not support a single universal weight.

### How candidate selection works

[The script](../calibration/candidates.py) tests 15 experimental measurements and two existing measurements, tokens and Halstead difficulty. It uses the same fixed regularization strength of 0.01 and training-only scaling as the earlier study. For each file the script sums raw baseline counts across functions. For candidate counts it uses sums, and for densities, maxima, entropy, NPath and Halstead difficulty it uses the maximum. A missing function measurement makes that candidate unavailable for the file. The script transforms each aggregate with `log1p`.

1. Hold out a whole project for evaluation. Each other project becomes an inner validation set in turn.
2. On these inner splits, compare the baseline against each one-feature addition available throughout the outer training set. Fit the regression using only the other inner projects. Choose the lowest mean project error. Keep the baseline on ties within 1e-10. Candidate ties follow alphabetical order.
3. Refit on all outer training projects. For a held-out unit missing the chosen feature, fall back to the baseline trained on those same projects. No fallback was needed in this run.
4. Predict ratings for the untouched outer project and repeat until each project has contributed one test result.

The nested comparison estimates the performance of this selection rule. We designed the study after exploring these datasets, and have not confirmed the result in a new corpus. The small number of independent projects limits generalization.

### What individual metrics showed

The separate one-at-a-time comparisons use exactly the same available observations on both sides. Looking at 17 candidates creates many opportunities to find an apparent improvement. These numbers describe leads for further study.

| Added measurement | Outcome | Baseline error | Error with addition | Projects improved |
| --- | --- | ---: | ---: | ---: |
| Local dependency edges | Java maintenance difficulty | 0.15492 | 0.14111 | 4 of 5 |
| Local duplicate statements | Java class splitting | 0.14722 | 0.12485 | 4 of 5 |
| Simple statements | C# severity | 0.09331 | 0.08908 | 6 of 8 |
| NPath on 1,939 supported methods | C# severity | 0.08545 | 0.08206 | 8 of 8 |

NPath lacked values for 556 C# methods. The supported subset had a lower baseline error. Its result cannot establish an improvement on the full sample. The nested procedure excluded NPath wherever training data had missing counts.

## Refactorings and formatting

The [behavior benchmark](../benchmark/README.md) exercises 16 authored pairs against independent expected results for 1,982 inputs per side. V2 matched 10 of 16 expected directions on the lowest function score and 11 of 16 on total loss. V1 matched eight on both. The expectations are design hypotheses. They are separate from the human labels above.

Two controls in [the results](../benchmark/results.md) expose a limitation of physical line counts.

| Transformation | Body lines | Simple statements | V2 score |
| --- | ---: | ---: | ---: |
| Wrap one expression | 1 to 4 | 1 to 1 | 78.44 to 75.83 |
| Pack three statements | 3 to 1 | 3 to 3 | 88.31 to 91.11 |

Simple statement counts stay constant in these controls. Replacing lines outright did not lower mean human-rating error on any of the four tasks. Keep both measurements available while testing other transformations. The score still responds to physical layout.

On a local Devflow scan, CRAPy returned experimental measurements for all 490 TypeScript functions and NPath for 384. Removing only the new JSON field reproduced the earlier v2 report. The same 30 functions triggered review with the same 56 findings. No project data enters a function's structural score.

## Reproduce the study

Run the following from the CRAPy root. The [benchmark protocol](../benchmark/README.md) covers the independent fixture tests. Initial data collection needs curl and network access to the pinned sources. The calibration step uses the ignored local cache after that.

```sh
cargo build --locked --release
cargo build --locked --release --example measure
P=target/calibration/env/bin/python
test -x "$P" || uv venv --python 3.13 target/calibration/env
uv pip install --python "$P" -r calibration/requirements.txt
"$P" calibration/candidates.py
"$P" -m unittest discover -s calibration -v
"$P" -m unittest discover -s benchmark -v
"$P" benchmark/run.py --check
cargo test --locked
```

The Rust helper appends candidate data only when invoked with `--experimental`. Existing calibration scripts retain their original row format. The analyzer never executes code under inspection. Only the separate benchmark runner executes its own fixed fixtures.

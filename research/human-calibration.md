# Can CRAPy learn weights from human judgments?

Changing only the seven weights leaves one blind spot. On the [C# long-method sample](https://zenodo.org/records/6520056), 66 of the 224 methods rated high or critical priority met every default structural limit. All seven penalties were zero. Every weighted average of those penalties would still give those methods 100 points.

We tested a second approach that uses measurements before CRAPy applies its limits. It predicted expert ratings of Java class maintainability and C# long-method severity better than counting lines alone. Evidence for method comprehension was weaker. This study used v1 as its baseline. [Scoring v2](../docs/scoring.md) now reports three experimental estimates separately from structural health and the verdict.

The [source catalogue](human-datasets.md) covers the studies and their intended use. The [full report](human-results.json) includes the data exclusions, metric counts, coefficients and held-out results for every project.

## How well did each model predict the human ratings?

Each row is a separate prediction task. Numbers are mean absolute errors on a scale from 0 to 1, averaged equally across held-out projects. Lower is better. For example, 0.155 means the prediction missed the human rating by 15.5 points on a 100-point scale on average. The final column counts projects where the model using uncapped metrics beat body lines alone.

| Human judgment | Training mean | Lines | V1 score | Reweighted penalties | Uncapped metrics | Wins vs lines |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Java method verification error | 0.1392 | 0.1392 | 0.1430 | 0.1526 | 0.1311 | 5 of 10 |
| Java method self-reported difficulty | 0.1539 | 0.1545 | 0.1557 | 0.1687 | 0.1541 | 5 of 10 |
| Java class maintenance difficulty | 0.2961 | 0.1868 | 0.2271 | 0.2175 | 0.1549 | 5 of 5 |
| Java class perceived difficulty | 0.2781 | 0.1912 | 0.2233 | 0.2073 | 0.1538 | 5 of 5 |
| Java class needs splitting | 0.2902 | 0.1749 | 0.2133 | 0.2091 | 0.1472 | 5 of 5 |
| C# long-method severity | 0.1771 | 0.1087 | 0.1313 | 0.1295 | 0.0933 | 7 of 8 |

The v1 score column uses a fitted mapping from score to each target. Its error measures how much information the score retains for this task. The v1 score itself measures policy compliance.

For C#, we also ranked methods by predicted severity and measured average precision for severity 2 or 3. The v1 score achieved 0.5774, reweighted penalties 0.6035, lines 0.7769 and uncapped metrics 0.8063. We averaged seven project scores. ShopifySharp had no high-priority examples, so it only contributes to the error comparison. These ranking scores do not establish a cutoff for blocking a change.

## What did people evaluate?

### Understanding a method

[Scalabrino et al.](https://sscalabrino.github.io/files/2019/TSE2019AutomaticallyAssessingCode.pdf) provide [responses and project revisions](https://dibt-research.unimol.it/report/understandability-tse/). The paper and CSV contain 444 responses from 63 participants, although the landing page describes an earlier count. The observations for fitting are 50 Java methods in ten projects. We averaged responses within each method.

- Verification error is one minus mean AU, the fraction of correct answers to three questions. The study assigns AU zero when a participant declines to attempt the questions. This outcome includes both opting out and answering incorrectly.
- Self-reported difficulty is one minus mean PBU, the fraction who said they understood the method. It captures perceived comprehension separately from answers.

We matched fully qualified signatures to pinned sources, checked parameter types for four overloads and recorded exact line ranges. The car-report files come from a mirror at the study revision. The StickyListHeaders file uses the submodule revision pinned by MyExpenses. The script checks source hashes, unique ranges, arity and body uniqueness on replay. The 50 methods include tests. The authors restricted method size and participants could inspect related classes. CRAPy sees only local structure. Holding out projects does not hold out reviewers.

### Maintaining or splitting a class

[Schnappinger, Fietzke and Pretschner, ICSME 2020](https://ieeexplore.ieee.org/document/9240684) released [304 public class assessments](https://doi.org/10.6084/m9.figshare.12801215). We matched archive paths and retained 292 Java files across five projects containing 4,182 measured functions. Two files failed UTF-8 decoding, one failed analysis and nine had no measurable methods.

The authors combined at least three expert ratings per file into four probabilities ordered from strong agreement to strong disagreement. We normalize for rounding and take the expected category index divided by three. We use disagreement with the positive maintainability and understanding statements. For the question about splitting code, agreement indicates greater need, so we reverse the index. This transformation assumes evenly spaced categories.

Each file contributes one observation. We aggregate its function measurements, including methods of nested types. We never assign a file rating to an individual method. These are expert expectations of effort. The study prioritized files with static metrics and excludes commercial sources from the public release.

### Prioritizing a long method for refactoring

[Luburić et al.](https://zenodo.org/records/6520056) published 2,574 manually assessed C# methods in eight projects. We use the final annotation divided by three. The [severity rubric](https://doi.org/10.36227/techrxiv.14159183.v4) ties levels 2 and 3 to priority in active development. It covers the "long method" smell. A general refactoring decision may also depend on responsibilities, interfaces and intended behavior.

We retained 2,495 methods. Two links pointed outside the pinned revision, 35 methods came from 19 rejected files, 13 ranges had no unique exact match and 29 bodies repeated a previously measured fingerprint. We kept the first occurrence in lock and archive order. The model uses CRAPy's measurements and the published final severity. It never uses the spreadsheet's metric columns as predictors.

## How we estimated weights

[The collector](../calibration/human.py) uses the [source lock](../calibration/human-lock.tsv) and the same Rust measurements as the CLI. [The fitting script](../calibration/weights.py) leaves out one whole project at a time. Each training observation has equal weight. Each project has equal weight in the reported mean error. These two choices give a small held-out project as much influence on the summary as a large one.

For each outcome, we fit separate nonnegative ridge regressions. Each method or file contributes one training row. We center and standardize predictors using the training fold. We minimize mean squared error plus 0.01 times the sum of squared standardized slopes. We chose that fixed penalty for this pilot. The intercept is free. We constrain slopes to be nonnegative so increasing a structural measurement cannot lower predicted difficulty. We clip predictions to the unit interval.

| Report key | Input to the regression |
| --- | --- |
| `training_mean` | Intercept alone |
| `body_lines` | Natural log of one plus total measured function body lines |
| `v1` | Mean of `100 - structural_health` across functions, divided by 100 |
| `equal_unrounded` | Mean of the seven penalty fractions before rounding their average |
| `reweighted` | Seven separate penalty fractions, each averaged across functions |
| `raw_totals` | Seven separate measurements, each summed across functions and transformed with `log1p` |
| `size_and_count` | Body lines and log of one plus function count |
| `raw_without_identical` | Same as `raw_totals` with the identical-branches column removed |

The last two checks test sensitivity to file size and rare signals. The extra count predictor did not improve the lines baseline here. Removing identical branches changed mean absolute error by at most 0.000312. Only one Java file and one C# method had a nonzero count. On the Java class splitting task that signal received 67% of the normalized uncapped slopes in the full fit. This illustrates how unstable a large coefficient can be when it rests on one example.

The uncapped comparison was exploratory. We added it after seeing how often default penalties were zero. For files it changes both the transformation and the aggregation, so the results cannot isolate which change helped. Only five to ten projects support each outcome. We have no untouched external confirmation of the model choice.

## How to read the fitted coefficients

In [the results](human-results.json), select an experiment and outcome. `weights_by_held_out_project` and `raw_totals_by_held_out_project` contain the training fits used for evaluation. `refit_all` and `raw_totals_refit` use the entire sample for inspection. The `raw_without_identical_refit` entry contains the refit excluding the rare branch signal, with a zero coefficient in its place. Each fit contains the intercept, slopes in the original input units described above and their shares of the slope sum. A null share vector means all slopes were zero.

For example, the C# severity model fitted on all methods assigned approximately 44.3% of the uncapped slope sum to lines, 28.3% to cognitive complexity, 21.9% to boolean operators and 5.4% to parameters. To reproduce a prediction, use the actual slopes and intercept with the transformed measurements. Shares alone discard the scale and offset. Correlated inputs can exchange weight across folds. A zero coefficient gives no reason to remove a check from the policy.

The samples provide no single human rating of whether Devflow should continue. Keep the existing deterministic limits while testing task-specific predictions on fresh projects. For a future decision rule, collect direct method-level judgments on generated code, record reviewer agreement and specify the cost of missed issues and unnecessary reviews before fitting. Test the final choice once on previously unseen repositories.

## Reproduce the results

Run from the CRAPy root. Use the existing calibration environment if present. Otherwise create it after building the helper.

```sh
cargo build --release --locked
cargo build --release --locked --example measure
P=target/calibration/env/bin/python
test -x "$P" || uv venv --python 3.13 target/calibration/env
uv pip install --python "$P" -r calibration/requirements.txt
"$P" calibration/weights.py
"$P" -m unittest discover -s calibration -v
```

The first run downloads 67 pinned files via curl and checks SHA-256. A changed download stops the run. The scripts cache the data under `target/calibration/human/`, read archives without executing project code and write only the aggregate [report](human-results.json) outside the cache. To verify a repeat run on the same environment, save its hash with `shasum -a 256 research/human-results.json`, rerun the fitting command and compare hashes. The Rust analyzer never loads the cache, Python models or participant data.

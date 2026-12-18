# External validation in five languages

V3 ranked Python functions closer to human readability ratings than v2 did. The TypeScript study has only four programs. The JavaScript study shows why faster reading and better understanding need separate checks. Rust tracing results depended on whether the program compiled. The six complete Go snippets produced a negative correlation with structural loss. We kept v2 as the default.

These studies measure different outcomes from the [Java file models](objectives.md). None supplied independent expert judgments of maintenance difficulty or the need to split a class. We did not apply those predictors to another language.

The [language profile study](language-profiles.md) compares global v3 with v3-language on 15 reserved projects. Here we compare both with v2 and human outcomes. We kept all score parameters fixed. See the [source catalogue](external-sources.md) for study design and provenance. The [machine-readable results](external-results.json) record the observations retained, exclusions, score versions and input hashes. No participant text or code appears in the report.

## TypeScript comprehension

[Flint, Dyer and Sharif](https://arxiv.org/abs/2602.04824) asked people to summarize code. We matched each of 88 answers from 22 participants to a task variant by comparing the presented file byte for byte with the [published variants](https://zenodo.org/records/17315820). We used the final grades from `rater_3_tiebreak`, as the authors do in `analyses/rq2.py`. The original CSV contains earlier grades.

The table reports correct answers over attempts and total structural loss across the functions in each program. Each loss cell lists the version with types first, followed by the version without types. Lower loss means simpler measured structure. Summing the deductions can produce a value above 100. It gives no extra vote to a task with more participants.

| Task | With types | Without types | V2 loss | V3 loss |
| --- | ---: | ---: | ---: | ---: |
| Vector2 | 10/10 | 9/12 | 93.53 / 93.53 | 84.27 / 84.27 |
| batch_get | 6/12 | 5/10 | 141.59 / 140.71 | 83.48 / 83.48 |
| cp | 6/12 | 6/10 | 326.14 / 326.14 | 170.58 / 170.58 |
| convertResults | 6/10 | 8/12 | unavailable / 98.41 | unavailable / 81.51 |

CRAPy's parser rejected the annotated version of `convertResults` at line 20, column 29. We kept the original file and omitted this pair from comparisons. Both v3 modes tied on the three complete pairs. With TypeScript references, the summed losses were 86.22 for Vector2, 88.69 for batch_get and 183.90 for cp. V2 moved only on `batch_get`, where the annotated version had three more measured body lines. Every model tied on worst-function health within each complete pair.

Readers answered 28 of 44 correctly in each condition overall. Both the participant and the task repeat across observations. Treating the 88 answers as 88 independent programs would inflate the evidence. These data cannot support a TypeScript weight or an instruction to add or remove annotations.

## JavaScript reading time and accuracy

[How Readable](https://www.howreadable.com/results/) publishes aggregate outcomes for six constructs. The [source page](https://www.howreadable.com/snippets/) includes only constructs with statistically significant results. Each construct has six pairs. We calculated the mean summed function loss per side over complete pairs. We used the first and second variants in the same order as the published outcome tables.

| First variant / second variant | Pairs measured | Seconds | Accuracy | V2 loss | V3 loss |
| --- | ---: | ---: | ---: | ---: | ---: |
| Expanded / simplified boolean | 6/6 | 28.0 / 30.6 | unavailable | 24.88 / 24.88 | 21.29 / 20.50 |
| Chained calls / intermediate variables | 6/6 | 30.5 / 39.3 | 89.2% / 93.8% | 22.05 / 22.46 | 12.47 / 15.51 |
| Extracted function / inline | 3/6 | 43.0 / 38.4 | unavailable | 31.30 / 21.18 | 26.32 / 19.31 |
| Positive / negative condition first | 6/6 | 17.3 / 19.3 | unavailable | 21.65 / 21.65 | 17.67 / 18.11 |
| Parentheses / no parentheses | 2/6 | 17.0 / 19.1 | 97.2% / 91.7% | 21.00 / 21.00 | 16.79 / 16.79 |
| Pure / impure function | 6/6 | 26.7 / 24.6 | unavailable | 14.56 / 12.73 | 10.63 / 9.12 |

All three scores preferred chained calls. Switching to JavaScript references preserved the direction or tie in each row. Readers who answered correctly finished faster with chains, but readers predicted the result more accurately with intermediate variables. Using the score alone to recommend removing those variables could work against comprehension.

Seven pairs had at least one side with no measurable function. We did not wrap top-level code or give it a perfect score. The human results cover all six pairs in each row. For extraction and parentheses the measured subset differs from the human sample, so the two sides of the comparison have different coverage. Even on complete pairs CRAPy measures only function bodies. We cannot infer a per-snippet accuracy rate from the published aggregates.

## Python readability

We used [CodeQual](https://github.com/dannybrahman/codequal-dataset)'s [CodeSearchNet test split](https://zenodo.org/records/17765078). It includes repository names and three human readability votes per submission. The loader ignores synthetic ratings. Seven of the 240 submissions had multiple measured functions. We kept the remaining 233 functions from 151 repositories, with 699 votes.

For each function we compared five minus the mean human rating with either body lines or structural loss. Higher values indicate greater difficulty. Spearman correlation measures agreement in ordering. The intervals use 2,000 paired bootstrap draws of entire repositories with seed 437. Larger repositories still contribute more observations to each pooled estimate.

| Predictor | Spearman correlation | Central 95% of bootstrap estimates |
| --- | ---: | ---: |
| Body lines | 0.360 | 0.211 to 0.492 |
| V2 loss | 0.408 | 0.273 to 0.533 |
| V3 loss | 0.477 | 0.356 to 0.588 |
| V3-language loss | 0.471 | 0.353 to 0.581 |

The paired difference between v3 and v2 was +0.069, with a bootstrap interval from +0.009 to +0.140. Switching from v3 to Python references changed the correlation by -0.006, with an interval from -0.018 to +0.005. We also regressed the ranks of each loss and the human difficulty ranks separately on the body-line ranks with an intercept. The correlation between the residuals was 0.264 for v2, 0.348 for v3 and 0.342 for v3-language. This checks whether the association survives a simple adjustment for size.

The ratings cluster near the readable end. The bootstrap accounts for repeated repositories and leaves possible reviewer dependence unresolved. These results concern perceived readability in one sample. They cannot establish a threshold for blocking a change, predict functional correctness or validate TypeScript behavior.

## Go readability

The [survey](external-sources.md#go-readability) has 12 snippets. We kept six with complete function declarations and summed losses over all functions within each snippet. We compared those totals with ten minus the mean rating. Higher values represent greater difficulty under our interpretation of the scale. The table gives Spearman correlations.

| Rating source | Ratings retained | Body lines | V2 | V3 | V3-language |
| --- | ---: | ---: | ---: | ---: | ---: |
| Raw survey | 474 | 0.600 | -0.314 | -0.600 | -0.600 |
| Published training CSV | 486 | 0.600 | -0.314 | -0.600 | -0.600 |

The two rating sources disagree on individual scores and counts but give the same order here. Each comparison has six observations. Structural loss often ranked the snippets in the opposite order to the survey. These data give no reason to infer a Go readability score from any of the models.

## Rust tracing

The [quiz study](external-sources.md#rust-tracing) supplied 64 programs. We excluded four because at least one function body matched the training corpus. We compared each remaining program's summed function loss with its error fraction, one minus the published accuracy. The answer key determines whether the program compiles. The parser can measure syntax even when Rust would reject a program for a type or ownership error.

| Group | Programs | Responses | Body lines | V2 | V3 | V3-language |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| All | 60 | 376,570 | 0.328 | 0.107 | 0.283 | 0.277 |
| Compiles | 26 | 166,232 | 0.436 | 0.113 | 0.511 | 0.482 |
| Does not compile | 34 | 210,338 | 0.143 | 0.040 | -0.041 | -0.024 |

These are Spearman correlations across programs. Among programs that compile, global v3 ranked errors closest to the quiz results. For programs that fail to compile, all three correlations with structural loss were near zero. The same readers can appear in several questions, and readers reaching later chapters may have more experience. Neither the number of responses nor the pooled correlation measures how well CRAPy predicts an individual reader's answer.

## Reproduce the comparison

Use the [v3 environment](scoring-v3.md#reproduce-the-results) and run from the project root.

```sh
cargo build --release --locked --example measure --bin crapy
P=target/calibration/env/bin/python
"$P" calibration/external.py --check
"$P" -m unittest discover -s calibration
```

[The loader](../calibration/external_data.py) checks the [pinned archives](../calibration/external-lock.json) and a hash of the extracted JavaScript sources, variant labels, column headers and outcomes. This allows markup outside the study to change. The Rust source archive adds a 667 MB download. The TypeScript study needs only the replication package. We never fetch the eye-tracking archive or run downloaded code.

[The evaluator](../calibration/external.py) uses cached corpus measurements where available. Otherwise it fetches and measures the locked training projects for these five languages. It screens same-language function fingerprints against those projects and checks Python repository names against all 90 projects. Four Rust programs matched training bodies. No other measured sample matched training bodies. This screening cannot rule out edited copies. The studies do not participate in score fitting.

Omit `--check` to regenerate the aggregate report. The [tests](../calibration/test_external.py) cover exact source matching, missing functions, duplicate bodies, human vote provenance, tied ranks and input hashes.

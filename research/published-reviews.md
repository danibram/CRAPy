# Published human judgments and review comments

We kept the current limits. Reducing the maximum body length to 40 lines gave four additional alerts on JavaScript methods that human evaluators did not label long. The separate review-comment sample gained one linked TypeScript alert. Neither source can tell us whether two independent reviewers would ask for a structural change before accepting a function.

We used fixed limits throughout. We did not fit thresholds to these labels, import them as [human ballots](confirmation.md), or mix them with the [blind AI votes](ai-strict.md). The [report](published-reviews.json) gives results for all linked functions and separately for repositories absent from the original measurement corpus, both project manifests for blind review and the 720 archived PR decisions. We compare repository names without case distinctions.

## JavaScript method length

[Sarafim, Delgado and Cordeiro](https://doi.org/10.5753/sbes.2024.3432) used multiple evaluators to annotate methods. We read the [published labels](https://github.com/d-sarafim/js-code-smells-dataset/blob/985184f2f2c5106e75534fc129a23e0a2a233d26/datasets_methods.csv) and resolved the eight commit prefixes from Table 1 of the paper. We required an exact file path, start and end line and a unique nonempty function. CRAPy analyzed the original complete files.

Of 420 records, 60 lacked matching source files, two encountered parser errors and 204 lacked a unique matching function. The remaining 154 included 35 of the 165 positive labels and 119 of the 255 negative labels. The difference in retention can bias the estimates. A method outside the long-method category can still merit a review for another reason.

| Sample | Policy | Long methods flagged | Others flagged | Sensitivity | Specificity | Balanced accuracy |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| All eight projects | Default | 30/35 | 5/119 | 85.71% | 95.80% | 90.76% |
| All eight projects | Maximum 40 lines | 30/35 | 9/119 | 85.71% | 92.44% | 89.08% |
| Seven new projects | Default | 30/35 | 5/117 | 85.71% | 95.73% | 90.72% |
| Seven new projects | Maximum 40 lines | 30/35 | 9/117 | 85.71% | 92.31% | 89.01% |

The new-project comparison excludes Chart.js. The paired 95% interval for the change in balanced accuracy across 2,000 project resamples runs from -3.81 to 0 percentage points on those seven projects. Both policies use all seven limits. A flag can come from a metric other than length.

## Python method length

The [PySmell study](https://www.sciencedirect.com/science/article/abs/pii/S0950584916301690) provides a separate [manual inspection file](https://github.com/chenzhifei731/Pysmell/blob/233afebac24c910be89d065ffa661ec72458a62c/pysmell/detection/example%20repository/manual%20inspection/LongMethod.csv). We used only its manual analysis column. We ignored threshold-based labels and the larger sets of definite examples.

Of 300 rows, two lacked source files and 102 lacked a unique function at the published start line. Both positive labels were in Matplotlib. We excluded both because the recorded lines 193 and 39 in the tagged sources lie inside functions that begin at 185 and 38. All 196 matches had negative labels. CRAPy flagged 40 with the default and 48 with the alternative. Sensitivity and balanced accuracy are unavailable.

## Comments across the five languages

[AACR-Bench v2.1](https://github.com/alibaba/aacr-bench/tree/93c953cb5abf6bebe2c24871fd9a8000c865e84d/dataset/v2.1) mixes AI and human sources. We required `is_ai_comment` to be explicitly false, the category to be Maintainability and Readability and the comment to refer to the right side. The [converter](https://github.com/alibaba/aacr-bench/blob/93c953cb5abf6bebe2c24871fd9a8000c865e84d/evaluation/converters/aacr_bench.py) maps the source commit to the base and the target commit to the head.

We required both files, at least one inserted or replaced head line in the cited range, and the same unique innermost function at both ends. We counted a repeated body only once. The data identify the origin of a comment. They cannot establish who drafted its final wording or whether the reviewer would block the change.

| Language | Comments | Linked functions | Default flags | Flags at 40 lines |
| --- | ---: | ---: | ---: | ---: |
| JavaScript | 5 | 2 | 1 | 1 |
| TypeScript | 9 | 6 | 1 | 2 |
| Go | 7 | 6 | 2 | 2 |
| Python | 9 | 5 | 2 | 2 |
| Rust | 1 | 1 | 1 | 1 |

The 20 matches include one Python case from a previously seen repository. Removing it leaves 6 default flags and 7 alternative flags on 19 functions. The comments include API design and readability concerns outside CRAPy's local rules. A matching flag does not establish that the analyzer found the same concern. The benchmark's rejected comments do not establish acceptance of a function. There are no negative cases for estimating specificity.

## Reproduction

Use the [calibration environment](review.md#reproduce-the-study). The [loader](../calibration/published_reviews.py) checks [source hashes and unavailable files](../calibration/published-reviews-lock.json). It reads source as text and never runs downloaded code. The repository stores aggregate results without reviewer text.

The check also runs the release CLI twice per matched file. It verifies the language, function range, seven metrics and verdict for each of the 370 matches under both policies. It fails if the CLI disagrees with the measurement program or the saved totals change.

```sh
cargo build --locked --release --example measure --bin crapy
target/calibration/env/bin/python calibration/published_reviews.py --check
```

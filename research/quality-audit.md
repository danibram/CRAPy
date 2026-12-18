# Review quality audit

JavaScript, TypeScript, Go, Python and Rust meet the acceptance criteria with the existing defaults. We use [strict blind AI consensus](ai-strict.md) for the review decision and check file coverage separately. The [independent human study](confirmation.md) is a future cross-check. Its votes have no role in this acceptance decision. The results describe agreement with the AI panel and cannot predict a particular maintainer's decision.

The [repository comparison](advisories.md) led to optional warnings on passing functions. A [separate study of 46 projects](warning-calibration.md) selected new length limits for Go and Rust and kept the original warning threshold for JavaScript, TypeScript and Python. Warnings do not count as successful detections in the audit.

## Live parser check

The [current replay](parser-quality.json) accepts 4,440 of 4,445 eligible files in the 15 reserved projects. Every language clears the proposed 99% threshold on these projects. We used the original failures to develop the [grammar compatibility pass](../docs/architecture.md#grammar-compatibility), so these figures describe regression coverage. They cannot establish a 99% rate on new repositories.

| Language | Parsed files | Rate | Additional functions measured |
| --- | ---: | ---: | ---: |
| JavaScript | 413/413 | 100% | 0 |
| TypeScript | 575/578 | 99.48% | 112 |
| Go | 2,923/2,923 | 100% | 0 |
| Python | 358/359 | 99.72% | 0 |
| Rust | 171/172 | 99.42% | 81 |

Five files still return errors. Two use TypeScript resource management in loops, one reaches the depth limit, one uses a Rust unit struct with a where clause and one uses a Python f-string format specifier. The [live check](../calibration/parser_quality.py) counts these files in the denominator. The original ranking and ballot studies retain their original population by excluding files that require a retry.

The [independent review sample](confirmation.md) uses 30 different projects. We also checked all eligible files in those releases, including files that contributed no functions to the ballot. The same 99% minimum applies separately to each language in each sample.

| Language | Parsed files in the 30 releases | Rate |
| --- | ---: | ---: |
| JavaScript | 464/466 | 99.57% |
| TypeScript | 2,235/2,237 | 99.91% |
| Go | 335/335 | 100% |
| Python | 228/228 | 100% |
| Rust | 411/411 | 100% |

Two Highlight.js files exceeded the depth limit. The parser rejected a TypeScript overload in Redux Toolkit and a type namespace export in Vitest. We screened projects for enough measurable functions to complete the ballot, so these rates can overstate coverage on other projects.

Run the check with the [calibration environment](review.md#reproduce-the-study).

```sh
cargo build --locked --release --example measure --bin crapy
target/calibration/env/bin/python calibration/parser_quality.py --check
```

## Acceptance criteria

We adopted the existing thresholds and the frozen 600-function AI study for this decision. We made that choice after seeing the results. The [earlier panels](ai-review.md) remain available for comparison.

1. Require the analyzer to parse at least 99% of eligible, non-generated files in each language on the [reserved projects](language-profiles.md). Keep every failed file visible as an error. Verify that a failed scan cannot produce a passing run.
2. Freeze the candidate before voting. Use three blind AI reviewers per language on new projects. Require all three submissions, two matching decisions and no opposing decision. Abstentions contribute no decision. Require consensus in every project and length band and each outcome in at least two projects. Weight projects equally and bands equally within each project. Require balanced accuracy of at least 0.65 and both sensitivity and specificity of at least 0.60 per language. Report both error counts separately.
3. Use the same functions for both rules and resample whole projects. Require the lower end of the paired 95% interval for the change in balanced accuracy to exceed zero. Repeat without the largest project and check that the direction holds. Report unavailable comparisons when a class is missing.
4. Require the existing CLI tests, score parity checks, calibration replay and refactoring benchmark to pass. Retain the current distinction between score, policy verdict and incomplete analysis.

## AI evaluation

Three AI agents reviewed each of the 291 functions. With strict consensus, Go and Rust met the numeric targets, JavaScript and TypeScript missed the sensitivity target and Python lacked consensus in one group. The [AI study](ai-review.md) reports majority results, cross-validation and a second blind sample. These 1,233 AI votes across both panels stay outside human calibration.

The [next strict test](ai-strict.md) used 15 fresh AI agents and 600 functions from 30 other projects. Each language reached the weighted targets on that sample with the existing defaults. The parser accepted 2,089 of 2,093 files. We fixed a Rust macro issue after freezing the sample and reproduced all 600 original tasks. TypeScript and Rust sensitivity fell below 60% in some runs that omitted a project. No AI votes entered the human study.

## Published human judgments

The [archive overlap check](review.md#can-the-archive-supply-two-reviewers-per-function) examined 1,273 distinct excerpts before selecting one per PR. No excerpt in the filtered archive had comments from two accounts. None matched either blind sample.

The [source comparison](published-reviews.md) linked 154 JavaScript methods and 196 Python functions to human assessments of method length. The default flagged 30 of 35 JavaScript methods labeled long. The 40-line alternative caught the same 30. All matched Python labels were negative. A separate set of 20 functions across five languages had review comments about maintainability or readability. Those comments provide no examples of acceptance. We kept these checks separate from the [blind review](confirmation.md).

## Baseline

The table uses the [reserved file counts](language-results.json) and the [historical PR comparison](review-signal-results.json). The two samples answer different questions. The PR numbers describe agreement with an indirect label. A missed request means the default passed the linked function. A flagged approval means the default called for review even though the PR received an approval.

| Language | Parsed files | Missed requests | Flagged approvals | Default balanced accuracy | With one fitted extra rule |
| --- | ---: | ---: | ---: | ---: | ---: |
| JavaScript | 413/413 | 11/19 | 11/31 | 0.533 | 0.533 |
| TypeScript | 563/578 | 48/80 | 49/183 | 0.566 | 0.600 |
| Go | 2,923/2,923 | 20/38 | 27/84 | 0.576 | 0.530 |
| Python | 358/359 | 22/39 | 46/139 | 0.552 | 0.630 |
| Rust | 168/172 | 15/30 | 25/77 | 0.588 | 0.556 |

TypeScript and Rust fell short of the proposed parsing target before the compatibility pass. The TypeScript cases include a file that hit the depth guard. Lowering parser safeguards would hide incomplete measurements. Keep the rejected cases in the denominator when comparing parser changes.

## Can a weighted model replace the limits?

We tested two [logistic models](../calibration/review_models.py) on the 720 archived decisions. We excluded the test repository and all its reviewers from each fit across languages. Each input is the natural logarithm of one plus the count. The models use the seven default metrics and the five [additional counts](review-signals.md). We gave each outcome half of the training weight and constrained every slope to be nonnegative. The penalty adds 0.02 times the sum of squared slopes to the weighted log loss. A positive linear score triggers review. These scores do not estimate rejection probabilities in routine code.

| Language | Default | Shared fit | Separate fit |
| --- | ---: | ---: | ---: |
| JavaScript | 0.533 | 0.501 | 0.475 |
| TypeScript | 0.566 | 0.571 | 0.570 |
| Go | 0.576 | 0.534 | 0.533 |
| Python | 0.552 | 0.551 | 0.637 |
| Rust | 0.588 | 0.550 | 0.598 |

Neither model reached 0.65 balanced accuracy in any language. The Python fit improved the most, but its sensitivity was 0.590 and the paired interval for improvement included zero. We kept both models out of the CLI and the independent review. The [full results](review-models.json) include held-out error counts and project intervals. Reproduce them with `target/calibration/env/bin/python calibration/review_models.py --check`.

## Independent check on archived refactor comments

I checked the [GitHub Code Review test split](https://huggingface.co/datasets/ronantakizawa/github-codereview/tree/c3e3c6e7e9f61e3e7a5b52894bcd440d586ae6ca/data/test) by Ronan Takizawa. Its [collection protocol](https://huggingface.co/datasets/ronantakizawa/github-codereview/blob/c3e3c6e7e9f61e3e7a5b52894bcd440d586ae6ca/README.md) treats changed files without inline comments as negative examples. Silence cannot establish approval. I checked the positive refactor examples only.

The SHA-256 of `test-00000-of-00001.parquet` was `120a3a5dea843dbac5eaa24cd11c81614407d95d56f4d706034ccebf7f8e1411`. I found 180 rows tagged `refactor` in the five languages. I kept rows with different author and reviewer handles, a positive comment line, changed code and a repository absent from the [review archive](review-observations.json). I compared handles and repository names without case distinctions. I passed each original and revised fragment to the [measurement binary](../calibration/measure.rs) with the recorded file path and experimental metrics enabled. I left the fragments unwrapped.

| Language | Eligible pairs | Both sides parsed | Both sides contained functions | One function per side and original comment in range |
| --- | ---: | ---: | ---: | ---: |
| JavaScript | 28 | 0 | 0 | 0 |
| TypeScript | 28 | 1 | 1 | 0 |
| Go | 21 | 0 | 0 | 0 |
| Python | 56 | 23 | 18 | 5 |
| Rust | 20 | 1 | 1 | 0 |

The dataset often cuts files around the review line. These fragment failures cannot estimate how often CRAPy rejects complete files. In three of the five Python pairs the original function ran to the end of the fragment, so I could not confirm its full extent. Both remaining comments concerned docstrings in TheAlgorithms/Python. None of these rows entered calibration.

## Requests on complete files

The [GoodCodeBench study](https://huggingface.co/papers/2612.07307) collected code quality tasks from GitHub reviews. We used the requests in the [pinned task manifest](https://huggingface.co/datasets/PeiyangLiu/GoodCodeBench/tree/6d12392b9c215def665ff727a44c35d65dd4cf37) and the original source files at the recorded commits. We did not run project code or use model ratings.

Of 38 tasks in scope, five came from projects in the corpus, the archived reviews or the blind study. Eight more lacked an exact match between the new side of the diff and the source through the last added line. Nine failed the function check, which requires the same unique innermost function at both ends of the review range.

| Language | Linked requests | Default flags | Additional candidate flags |
| --- | ---: | ---: | ---: |
| JavaScript | 1 | 1 | 0 |
| TypeScript | 2 | 1 | 0 |
| Go | 5 | 2 | 0 |
| Python | 0 | 0 | 0 |
| Rust | 8 | 2 | 0 |

CRAPy flagged six of the 16 functions. It flagged four of the eight requests tagged complexity, modularity or duplication. The other categories cover API design, readability and testability. A flag can have a different cause from the reviewer's request. The sample lacks approvals and Python examples, so it cannot establish specificity, balanced accuracy or the quality of the Python candidate.

The [case report](review-requests.json) records task IDs, file hashes, function ranges and decisions. Run `target/calibration/env/bin/python calibration/review_requests.py --check` after building both release binaries. The [replay](../calibration/review_cli.py) checks each function against the CLI on the full source file.

## Verification record

The original studies used [this dependency lockfile](../calibration/study/Cargo.lock). Replay compares every dependency with the current lockfile, allowing only CRAPy's own package version to change. The offline measurement format stays at 0.2.0. CLI reports record the installed release version.

Use the [calibration environment](review.md#reproduce-the-study). The commands read pinned projects and archived AI votes. They require no human forms or votes.

```sh
set -e
P=target/calibration/env/bin/python
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release --example measure --bin crapy
"$P" -m unittest discover -s calibration
"$P" -m unittest discover -s benchmark
"$P" calibration/language_profiles.py --check
"$P" calibration/parser_quality.py --check
"$P" calibration/review.py --check --replay
"$P" calibration/ai_strict.py --check
"$P" calibration/advisories.py --check
"$P" calibration/warning_typescript.py --check
"$P" benchmark/run.py --check
```

The benchmark reproduced 1,982 inputs in 16 Python pairs. The release CLI analyzed the mixed example with the expected language models. The [CLI tests](../tests/cli.rs) verify that all five languages flag identical branches on the correct line and stop flagging them when the alternatives differ. Separate tests check that invalid source still prevents approval after a grammar retry.

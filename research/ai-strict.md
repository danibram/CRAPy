# Strict consensus with blind AI reviewers

We use this study to accept the current review limits for all five languages. It measures agreement with AI judgments. The [human comparison](confirmation.md) is future work. Each language has three separate AI reviewers with fresh contexts. They use the same underlying model and can share biases.

## Results

The current CLI limits met all three weighted targets in each language on this sample. The 15 agents submitted [1,800 AI votes](../calibration/ai-strict-votes.jsonl). They reached strict consensus on 573 of 600 functions. We excluded 26 splits and one Python case with two abstentions. All 120 project and length groups retained consensus cases.

| Language | Parsed files | Consensus out of 120 | Balanced accuracy | Sensitivity | Specificity | Missed requests | Flagged acceptances |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| JavaScript | 395/396 | 110 | 88.18% | 79.02% | 97.33% | 7 | 2 |
| TypeScript | 823/825 | 113 | 76.60% | 60.13% | 93.07% | 15 | 5 |
| Go | 190/190 | 117 | 87.73% | 87.76% | 87.70% | 3 | 11 |
| Python | 486/486 | 118 | 84.15% | 86.82% | 81.48% | 4 | 16 |
| Rust | 195/196 | 115 | 80.89% | 70.00% | 91.79% | 8 | 7 |

Error counts are unweighted. TypeScript caught 21 of 36 requests, or 58.33% without weighting. Equal weights for projects and length bands gave 60.13%. Omitting one project at a time moved TypeScript sensitivity between 55.47% and 68.38%. Rust fell to 59.32% without rust-bindgen. These are sample estimates. The earlier [AI panels](ai-review.md) still show lower sensitivity for JavaScript and TypeScript and an unresolved Python group.

The 40-line alternative raised the point estimates for balanced accuracy in every language. No paired 95% interval had a lower bound above zero. We kept the production limits. The [full report](ai-strict.json) includes raw and weighted rates, each omitted project, disagreements, parser errors and both policies.

## Parser coverage

Rust initially parsed 194 of 196 eligible files. In rustup the grammar rejected spaces between a dollar sign and a metavariable inside macro repetitions. The [compatibility pass](../docs/architecture.md#grammar-compatibility) accepts this form only after validating the complete tree and the metavariable's context. Rust now parses 195 files. A field attribute in a destructuring pattern in rust-bindgen still fails. This coverage figure includes the file used to develop the fix.

The draw excludes files recovered by this new adaptation to reproduce the original sample. The live coverage check includes them and counts the remaining failures. The CLI replay checks both policies on full files, matching each sampled function's original range, language profile, metrics and verdict.

## Protocol before voting

The [frozen sample](ai-strict-sample.json) has 600 functions from [30 releases](../calibration/ai-strict.tsv). Each project is absent from the previous review panels, corpus and PR archive. Project selection required available tagged archives and enough measurable functions in all four length bands. We excluded generated files, tests, repeated bodies, archived PR bodies and functions from the original panel. The functions in this draw also have no body overlap with the second panel.

Sample five functions at random per project per band with seed 437. Give each project and each of its four bands equal weight, divided among functions with strict consensus. The draw uses no alert information. The earlier study oversampled extra alerts to evaluate two particular rules. For this test of overall decision quality we use the same design in all languages and draw more functions in each band. No votes carry over.

Every reviewer receives the same question about requesting structural changes, with 12 forms per language in a separate shuffled order. Reviewers see source snippets and language names. They do not see the thresholds, projects, predictions or each other's votes. A request requires a reason. Require all three submissions, at least two matching decisions and no opposing decision. Ignore abstentions as decisions. Keep disagreements in the report. Require every project and band to have consensus on at least one case, and each outcome to occur in at least two projects. A majority cannot resolve a split.

Test the default against the [audit thresholds](quality-audit.md#acceptance-criteria). Require at least 0.65 balanced accuracy, 0.60 sensitivity and 0.60 specificity in each language, plus 99% file coverage. Test one alternative from the previous study, changing the maximum number of code lines from 60 to 40. Keep the default whenever it meets the targets. If the default misses a target, require a replacement to meet all three targets, a positive lower bound on the paired improvement across 2,000 project resamples and a positive improvement after omitting each project. Report both policies. Do not change production defaults on AI evidence.

## Reproduction

Use the [calibration environment](review.md#reproduce-the-study). The check rebuilds the earlier sample in memory if the local key is absent. It verifies the exclusions, regenerates the new sample and replays the archived AI judgments. It also checks the [optional length warning](advisories.md) against each complete file and requires unchanged scores, verdicts and exit codes. It fails on a changed sample, missing or duplicate votes, a changed report, CLI discrepancies or a language below target. Running fresh AI agents can yield different judgments.

```sh
P=target/calibration/env/bin/python
cargo build --locked --release --example measure --bin crapy
"$P" calibration/ai_strict.py --check
```

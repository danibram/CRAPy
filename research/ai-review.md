# Blind review by AI agents

Two panels of three AI agents each reviewed 411 functions in total. The six agents used separate contexts and the same underlying model. No person supplied these 1,233 votes. The agents can share biases and may recognize public code. The results describe agreement with AI judgments. The later [strict AI panel](ai-strict.md) determines acceptance. We reserved the [human review study](confirmation.md) for future validation.

## Decisions on the 30 original forms

The three agents agreed on 267 of 291 functions and split on 24. They cast 658 votes to accept and 215 to request changes. Nobody abstained. Before analysis, agent Alpha reported transposing answers 6 and 7 on `typescript-03`. We exchanged the decisions and reasons while keeping the original task IDs. The [vote archive](../calibration/ai-votes.jsonl) includes that correction.

The table gives the current policy's weighted rates against the majority of AI votes. The two error columns count individual functions before weighting. The last column gives the weighted balanced accuracy of the recalibrated limits on held-out projects.

| Language | Majority requests | Missed | Flagged acceptances | Sensitivity | Specificity | Balanced accuracy | Recalibrated |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| JavaScript | 15/48 | 7 | 3 | 0.533 | 0.909 | 0.721 | 0.615 |
| TypeScript | 16/79 | 9 | 4 | 0.601 | 0.900 | 0.750 | 0.713 |
| Go | 13/48 | 4 | 4 | 0.692 | 0.886 | 0.789 | 0.790 |
| Python | 15/68 | 5 | 4 | 0.963 | 0.900 | 0.932 | 0.881 |
| Rust | 8/48 | 1 | 3 | 0.875 | 0.925 | 0.900 | 0.813 |

We oversampled additional alerts in Python and TypeScript. For example, CRAPy detected 10 of 15 Python requests. The five misses came from groups with little weight, giving 0.963 weighted sensitivity compared with 0.667 unweighted. TypeScript's unweighted sensitivity was 0.438. See the [complete results](ai-review.json) for the unweighted counts, individual agents and fold choices.

Strict consensus excluded the split decisions. Go and Rust still met all three numeric targets. JavaScript and TypeScript fell below 0.60 sensitivity at 0.563 and 0.558 respectively. In Python the eight splits left one sampling group without consensus, so we cannot give a strict estimate. The majority comparison alone would put four languages above the thresholds.

Scaling all seven limits together reduced balanced accuracy in four languages. Go gained 0.001, with a paired 95% interval from -0.092 to 0.111. The fixed extra check in TypeScript caught five more requests and flagged 26 more accepted functions. The Python check caught five more and flagged 15 more accepted functions. Their weighted gains were 0.007 and 0.004. Both intervals crossed zero. We kept the production limits.

## Analysis plan

Each agent reads all 30 forms in a different shuffled order. Each sees the same 291 functions, language names and review question. Agents do not get the analyst's key, scores, thresholds or other votes. They decide whether to request structural changes, accept or abstain for lack of context. Requests require a reason. The analyst checks the original study fingerprint, each form's ordered task IDs and exactly one vote per agent per task.

We report both of these analyses, specified before opening the votes.

- The strict comparison uses the [frozen protocol](confirmation.json). Two matching decisions suffice only if nobody votes the other way. A group without consensus prevents a strict estimate for that language.
- The exploratory comparison uses two matching decisions out of three, even when the third disagrees. A case without two matching decisions remains unresolved. We report the number of split votes and the effect of using strict consensus. Neither analysis treats an abstention as approval.

We keep the same project, length and oversampling weights for both analyses. We compare the current limits and the fixed TypeScript and Python additions. We also try recalibrating the seven limits together in each language, using the existing [scale factors](../calibration/review.py). For each held-out project we choose the factor with the best weighted balanced accuracy on the other projects. Ties follow the existing order with the default first. Each test prediction comes from a fit that excluded its entire project. We repeat the procedure after omitting each project. We skip estimates when a required outcome or sampling group is absent.

The paired interval resamples projects 2,000 times with the held-out predictions fixed. It does not account for model choice or dependence among agents. A factor fitted to all six projects describes a possible follow-up experiment. Its training performance cannot count as validation. The [audit criteria](quality-audit.md#acceptance-criteria) provide reference points. AI results cannot authorize changes to the production defaults.

## Follow-up design

After inspecting the first panel's misses, we chose one alternative for JavaScript and TypeScript. Keep the six other limits unchanged and request review above 40 code lines. The first panel's results for this rule are exploratory. We also compare it with archived PR decisions, which are indirect labels.

For a separate test, take the first six repositories per language in [corpus order](../calibration/corpus.tsv) with at least two newly flagged functions. These repositories appeared in previous measurement studies but none contributed to the first AI panel. Exclude bodies from the first panel and archived PR cases. Use the same length bands and weights, with two draws per nonempty group, seed 437. In the 41 to 110 band draw two newly flagged functions and two others. This selects projects where the change can affect reviews. Do not extrapolate its frequency to all repositories.

Freeze these 120 functions before a fresh panel of three AI reviewers sees the forms. Keep the same question, majority and strict consensus checks. Compare only the default and the 40-line alternative on this sample. The original pilot required a human follow-up. The current [audit](quality-audit.md) uses the later strict AI panel for acceptance.

## Does a 40-line limit transfer?

On the original panel, changing the line limit raised majority balanced accuracy from 0.721 to 0.806 for JavaScript and from 0.750 to 0.844 for TypeScript. We chose the rule after seeing those votes. On the [archived PR proxy](review.md), JavaScript stayed at 0.533 and TypeScript dropped from 0.566 to 0.545.

Three new agents agreed on 117 of the 120 [follow-up functions](ai-length-sample.json). In each language the alternative caught five more requests and flagged seven more accepted functions. The table shows weighted balanced accuracy and paired project intervals for the change against the AI majority.

| Language | Default | Above 40 lines | Change | 95% interval |
| --- | ---: | ---: | ---: | ---: |
| JavaScript | 0.8177 | 0.8176 | -0.0001 | -0.0396 to 0.0299 |
| TypeScript | 0.8485 | 0.8849 | +0.0364 | -0.0062 to 0.0911 |

TypeScript improved after removing any one project, but the interval still crossed zero. Strict consensus led to the same decision for both languages. The [follow-up results](ai-length.json) include both comparisons and the archived PR check. The [second vote archive](../calibration/ai-length-votes.jsonl) contains 360 AI votes.

Use the [experimental configuration](../profiles/ai-length-v1/js-ts.toml) only for comparisons on JavaScript or TypeScript input. The CLI applies one configuration to all languages in a run.

## Reproduction

Use the [calibration environment](review.md#reproduce-the-study). The commands reconstruct the samples from pinned sources and replay the recorded judgments. A new panel could vote differently.

```sh
P=target/calibration/env/bin/python
cargo build --locked --release --example measure --bin crapy
"$P" calibration/confirmation.py --prepare
"$P" calibration/confirmation.py --check
"$P" calibration/ai_review.py --check
"$P" calibration/ai_length.py --check
target/release/crapy examples/mixed/hello.ts --config profiles/ai-length-v1/js-ts.toml
```

The first check verifies the 291 original functions with the CLI. The last Python command regenerates the 120 follow-up cases and verifies both CLI configurations. The JSON reports pin the vote archives by SHA-256. The human importer rejects forms marked with `reviewer_type` equal to `ai`.

# Which extra review checks are worth testing?

Two checks merit a blind review. The first flags Python functions with more than 14 simple statements. The second flags TypeScript functions with more than four distinct dependencies between local names. Across 720 archived reviews, these two checks caught 16 additional requests and flagged 13 additional approvals. Neither check affects the CLI.

This is a follow-up on the [same PR decisions](review.md#how-we-matched-reviews-to-functions). Those decisions apply to the whole PR. Codex classified the structural reasons from comment excerpts. A reviewer who approved a PR may still have wanted a particular function changed. We have no direct human votes on the new pairs yet.

## Additional checks

We kept every existing flag. For each held-out project, we also removed all other cases by its reviewers from the training set. We then selected at most one extra check on the remaining projects in the same language. The table shows balanced accuracy on the held-out cases. The final two columns count changes from the default for the selected check.

| Language | Default | Always flag repeated statements | Select one extra check | Extra requests caught | Extra approvals flagged |
| --- | ---: | ---: | ---: | ---: | ---: |
| JavaScript | 0.533 | 0.543 | 0.533 | 0 | 0 |
| TypeScript | 0.566 | 0.555 | 0.600 | 8 | 6 |
| Go | 0.576 | 0.585 | 0.530 | 1 | 10 |
| Python | 0.552 | 0.579 | 0.630 | 8 | 7 |
| Rust | 0.588 | 0.576 | 0.556 | 2 | 10 |

Flagging any repeated simple statement inside a function recovered 19 of the 116 missed requests. It also flagged 47 more approvals. Only eight of the recovered requests concerned reuse. Repetition within a function cannot tell us whether another module already offers the same operation.

The [evaluator](../calibration/review_signals.py) tries the default first. It considers the maximum expression operator count, local dependency edges, reassignments, simple statements and repeated simple statements in that order. Each check uses strict greater-than against the [language reference](../profiles/models-v3-language.json), twice that value or half of it rounded down. The last candidate flags any repeated statement. Ties in training balanced accuracy favor the first rule. The [metric definitions](../docs/experimental.md) describe what the parser can recognize.

All 96 Python folds chose the same limit on simple statements. All 141 TypeScript folds chose the same limit on dependency edges. Without the largest project per language, refitting still improved Python from 0.565 to 0.639 and TypeScript from 0.555 to 0.592. One TypeScript project, Vite, also contributed to the unlabeled reference scales. Excluding its reviews gave 0.569 and 0.603.

The [results](review-signal-results.json) include 2,000 paired project resamples. The central 95% of changes ranged from +1.8 to +13.7 percentage points for Python and +0.2 to +7.1 for TypeScript. These ranges hold fitted predictions fixed. They omit uncertainty from trying multiple checks and selecting the two most promising languages on this sample. The folds share training cases. Repeated selection of a rule does not count as independent confirmation.

## How much can we compare within the same project?

We paired every request with every approval in the same language and group. A score earns one point if the request has greater structural loss, half for a tie and zero otherwise. For the default rule we use the binary review flag. We first average within each group, then weight groups equally. A group with only one outcome contributes no comparison.

| Language | Projects with both outcomes | Accounts with both outcomes | Pairs sharing project and account | Default concordance on these pairs, averaged by group |
| --- | ---: | ---: | ---: | ---: |
| JavaScript | 1 of 32 | 0 of 38 | 0 | unavailable |
| TypeScript | 14 of 141 | 5 of 183 | 9 | 0.800 |
| Go | 2 of 57 | 0 of 68 | 0 | unavailable |
| Python | 8 of 96 | 7 of 126 | 7 | 0.792 |
| Rust | 3 of 50 | 3 of 67 | 4 | 0.833 |

Only 20 pairs share both project and reviewer. Some pairs reuse a function. These data cannot separate code structure from reviewer preferences across the five languages. The results also report rankings by line count, v2, v3 and v3-language. The [measurements](review-signals.json) use a sequential number for each distinct lowercased account name. An account can use automated assistance.

## Testing the extra work on reserved projects

We replayed both rules on five projects outside the review archive. We excluded Matplotlib because it appeared in the archive. We removed bodies present in the same language in the training corpus, the review archive or the first blind sample. We kept each remaining body once per language. These functions have no review labels. The counts measure how often the rules would trigger.

| Language | Functions | Default flags | Additional flags |
| --- | ---: | ---: | ---: |
| TypeScript | 4,154 | 177 | 45 |
| Python | 4,479 | 394 | 48 |

The [second ballot](../calibration/review_pairs.py) tests whether reviewers ask for more structural changes on those extra flags. For each project we shuffled the newly flagged functions and the controls with seed 437. We drew three pairs without replacement, matching each flagged function to the closest available control by body lines within two lines. All 15 pairs matched within one line. Both sides passed the default checks. The [sample record](review-pairs.json) lists projects, counts and hashes.

The page shuffles the 30 functions and hides the pairs, metrics and flags. Give independent reviewers only the HTML file. Keep the key and this report separate. Use the same [vote rules](review.md#blind-review) for both forms. A comparison requires consensus on both functions. Report pairs where only the flagged function needs review alongside pairs where only the control does. The importer also counts ties and incomplete pairs. This deliberately balanced pilot cannot estimate the fraction of all flags that reviewers would accept.

## Reproduction

Use the [calibration environment](review.md#reproduce-the-study). The first command checks the saved measurements offline. The replay verifies the source snapshots and reruns the Rust analyzer. Build the first ballot before drawing the second to exclude the earlier cases.

```sh
P=target/calibration/env/bin/python
"$P" calibration/review_signals.py --check
"$P" calibration/review_signals.py --replay --check
"$P" calibration/ballot.py --prepare
"$P" calibration/review_pairs.py --prepare
"$P" calibration/review_pairs.py --check
open target/reviews/pairs/index.html
```

Keep the two sets of downloads in separate directories. To analyze the second set, run the following command after collecting votes.

```sh
"$P" calibration/review_pairs.py --votes target/reviews/pairs/votes/*.json
```

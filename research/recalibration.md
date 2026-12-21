# CR-064. Recalibrating the review limits

The first round **failed** with 60 actionable functions and 40 noise labels out of 100. We raised the cognitive complexity limit from 15 to 20 and tested it on ten new projects. The second round **passed** with 76 actionable functions and 24 noise labels out of 100. Only the second confirmation counts as independent evidence for the final limits.

[E4](e4.md) counted 100 findings on 67 functions. An agent edits a function, and one edit can address several findings. We counted each of the 429 functions across [30 new projects](recalibration-projects.json) once. Reviewers called a function actionable if they could name a change worth making for at least one finding.

## Choosing the limits

We drew 192 functions that the old limits flagged on ten projects. Before labeling them, we set two requirements for a candidate policy. It had to flag at least 60 functions, and at least 75% of those had to be actionable. Among policies that qualified, we chose the one that caught the most actionable functions. It flagged 120, of which 90 were actionable.

The first policy flagged a function if any of these conditions held.

- `cognitive > 15`
- `code_lines > 80` and `cognitive > 5`
- `nesting > 4`
- `identical_branches > 0`

The old length limit was 60 lines regardless of complexity. Under the candidate policy, cyclomatic complexity, parameter count and boolean operators alone no longer trigger review. They remain informational.

We required at least 70 actionable functions out of 100 and at least 99% of eligible files parsed in each language. More than 35 noise labels required recalibration. The first confirmation on ten other projects missed both the actionable and noise targets.

We then used all 292 labeled functions for tuning. Changing only the first condition to `cognitive > 20` cleared 75% in both samples. Of the functions the final policy flagged, 64 of 72 in `tune` and 53 of 69 in `confirm-1` were actionable. We had seen both sets of labels when we chose 20. We fixed that limit before scanning the last ten projects.

## Blind review

Opus and Astra judged each function independently without tools. When they disagreed, Sonnet voted. Two votes decided the label. A function without a majority counted against the actionable target.

| Confirmation | Opus actionable | Astra actionable | Both actionable without a tiebreak | Majority actionable | Noise |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Round 1](recalibration-confirm-1-votes.json) | 47 | 79 | 47 | 60 | 40 |
| [Round 2](recalibration-confirm-2-votes.json) | 58 | 85 | 56 | 76 | 24 |

Astra asked for changes much more often than Opus. Sonnet sided with a request for change on 13 of 32 disagreements in round 1 and 20 of 31 in round 2. Neither round would have reached 70 on agreement alone.

CRAPy parsed 473 of 474 eligible TypeScript files in round 1 and 1,235 of 1,237 in round 2. It parsed every eligible Go, JavaScript, Python and Rust file in both confirmations.

## What the 76 is made of

| Language | Actionable | Sampled in round 2 |
| --- | ---: | ---: |
| Go | 8 | 12 |
| JavaScript | 26 | 30 |
| Python | 9 | 18 |
| Rust | 10 | 10 |
| TypeScript | 23 | 30 |

JavaScript and TypeScript accounted for 60 of the [100 functions](recalibration-confirm-2.json) because Go, Python and Rust each ran out of flagged functions before reaching 20. Raising the quota to 30 per language gave us 101 functions. We took the first 100 after shuffling, leaving out one Rust function.

Giving each language equal weight also yields 76%. In Python, only half the functions were actionable. These groups are small. One file in htmx, `src/htmx.js`, supplied 15 of the 30 JavaScript functions. Reviewers called 14 of those 15 actionable.

When only `cognitive` triggered review, 42 of 65 functions were actionable. Length alone flagged three functions, two actionable. Nesting alone flagged one, also actionable. Reviewers called every function that exceeded two or more limits actionable in both confirmations, 31 of 31 in round 2 and 26 of 26 in round 1.

## Cognitive complexity

Round 1 combines tuning and the first confirmation. Round 2 includes a [separate draw](recalibration-mild-votes.json) of 37 functions with scores of 16 to 20 that the final limits left unflagged. Reviewers called 16 of those actionable. None of the 37 counted toward confirmation.

The protocol grouped scores into 16-20, 21-30 and 31+. The table uses the four bands in the [recorded result](recalibration.json). Each cell gives the actionable count over all labeled functions in that band.

| Cognitive complexity | Round 1 | Round 2 |
| --- | ---: | ---: |
| 16-18 | 16/52 | 9/27 |
| 19-22 | 37/58 | 13/25 |
| 23-30 | 42/52 | 20/33 |
| 31+ | 54/56 | 49/51 |

The actionable share rose with complexity in both rounds, but at 23-30 it fell from 42 of 52 to 20 of 33 across rounds. The two bands spanning 16-22 in round 2 mix 15 flagged functions from confirmation with the 37 unflagged functions drawn separately. Their proportions depend on how many we drew from each sample.

## What the votes cannot tell us

These are AI judgments. We did not ask human maintainers whether they would make the changes. We did not test whether the edits improved the code.

We sampled flagged functions for confirmation, alternating projects within each language and using language quotas. The 76 of 100 describe that draw. We cannot generalize that fraction to all functions or even to all flagged functions.

Higher limits also drop requests the reviewers thought worthwhile. Of the 103 actionable functions in the original [tuning sample](recalibration-tune-votes.json), the final policy still flags 64 and misses 39.

## Replay

Run `python3 -I tests/acceptance/cr064.py` from the repository root to verify the recorded samples, prompt and votes and recompute the [result](recalibration.json). The test runs offline. To repeat the draws with seed 437, run `python3 -I calibration/recalibration.py --archives DIR --metadata DIR --binary BIN --check` with the pinned archives, project metadata and CRAPy built at `c28dfd6`.

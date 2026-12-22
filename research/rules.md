# CR-034. Why we withdrew four opt-in rules

None of the four rules will ship in 1.0. For three rules, reviewers judged at most 11 of 40 warnings actionable. We found too few examples of `redundant_wrapper` to judge it. All four were off by default. The code remains in merge commits `7b3e7d0` and `c587242`.

## Actionable warnings

Two AI reviewers, Opus and Astra, independently judged whether each warning warranted a concrete change. Sonnet voted when they disagreed. Two votes decided the label. We counted warnings without a majority as noise.

| Rule | Original sample | Highest actionable share with at least 12 warnings left |
| --- | ---: | ---: |
| `swallowed_error` | 6 of 40 | 5 of 22 |
| `stub` | 10 of 40 | 9 of 17 |
| `unsafe_cast` | 11 of 40 | 5 of 12 |
| `redundant_wrapper` | 4 of 6 | Too few warnings |

We fixed the thresholds and seven filtering conditions before the vote. A rule could advance to confirmation if at least 70% of its warnings were actionable. Otherwise, we tried each condition alone and each pair. A filter had to leave at least 12 warnings, at least 75% of them actionable. None qualified.

With fewer than 12 warnings, `redundant_wrapper` went straight to confirmation unchanged. The same sampling filters left only 2 warnings across ten new projects, below the minimum of 10. We left the other three rules' warnings on those projects unlabeled for a future release.

## Limits and replay

We scanned published code from 30 mature projects. The sample covered 16 of them. JavaScript and TypeScript accounted for 120 of 126 warnings. We cannot draw conclusions about Go, Python, Rust or code an agent has just written.

Run `python3 -I tests/acceptance/cr034.py` from the repository root to recompute the decision offline. [The study record](rules.json) includes the votes, reasons and conditions that would silence each warning.

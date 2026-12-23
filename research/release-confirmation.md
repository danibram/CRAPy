# CR-053. Confirming the release candidate

Release candidate `ce29636` **passed**. AI reviewers called 73 of 100 flagged functions actionable and 27 noise. We required at least 70 actionable functions and at least 99% of eligible files parsed in each language.

Opus and Astra reviewed each function independently. They agreed that 58 were actionable and 19 were noise. Sonnet broke the 23 ties, calling 15 actionable and 8 noise. Without a tiebreak the candidate would have fallen short.

## What the 73 covers

We reserved ten projects for this check, two per language, before we began the [CR-034 study of opt-in rules](rules.md) and the [CR-032 study of near-clones](near-clones.md). We drew the sample before CR-052, which leaves the analysis unchanged.

| Language | Eligible files parsed | Sampled functions judged actionable |
| --- | ---: | ---: |
| Go | 1,261 of 1,273 | 19 of 25 |
| JavaScript | 25 of 25 | 1 of 2 |
| Python | 3,980 of 3,980 | 18 of 25 |
| Rust | 1,722 of 1,728 | 16 of 23 |
| TypeScript | 10,223 of 10,224 | 19 of 25 |

Go came closest to the parsing threshold at 99.06%. Almost all 12 Go files the parser rejected used Go 1.26's `new(expr)` syntax.

We sampled by language quota, so we cannot generalize the 73 of 100 to all flagged functions. CRAPy flagged no functions in kue and only two in multer. That leaves too little evidence to confirm the limits for JavaScript.

| What triggered review | Actionable |
| --- | ---: |
| `cognitive` alone | 27 of 44 |
| `code_lines` alone | 4 of 13 |
| Two or more rules | 42 of 43 |

When length alone triggered review, the models called 9 of 13 functions noise. We changed no limits based on these votes. Testing a different length limit requires new projects.

The votes tell us where models saw a change worth making. We did not ask human maintainers whether they would make those changes.

## Later changes

The 1.0.0 candidate gives exactly the same measurements as `ce29636` for all 100 sampled functions.

CR-071 expanded the syntax the parser accepts. We compared the 1.0.0 candidate with `ce29636` on 57,151 files across 40 projects. The candidate parsed every file that `ce29636` could parse and returned identical measurements for every function that `ce29636` measured. It parsed 31 more files. CRAPy flagged 19 functions in those files. None of the 19 were eligible for the original sample.

## Replay

Run `python3 -I tests/acceptance/cr053.py -v` from the repository root to recount the [recorded votes](release-confirmation.json) and check both thresholds offline.

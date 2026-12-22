# CR-032. Why CRAPy reports only exact copies

CRAPy will keep reporting only exact copies across files with `--context`. In boilerplate, 54% of renamed matches and 52% of edited matches were false positives. Both exceeded the 30% rejection threshold. The prototype stays out of CRAPy. Copy reports do not affect scores or verdicts.

| Match | Families found | Real copies in sample | Worth merging | False positives in boilerplate |
| --- | ---: | ---: | ---: | ---: |
| Exact | 167 | 39 of 40 | 22 of 40 | 1 of 30 |
| Names or literals changed | 130 | 19 of 40 | 7 of 40 | 19 of 35 |
| Lines added or removed | 196 | 20 of 40 | 8 of 40 | 16 of 31 |

We studied five projects with agent instruction files: tldraw, Nitro, Locust, Elysia and NiceGUI. The prototype compared functions of at least 50 tokens across files for all three classes. Edited matches required at least 80% similarity across sequences of five tokens. We counted a pair as boilerplate if either file path indicated tests, examples, templates, schemas, types, migrations or benchmarks.

We sampled one pair per selected family, rotating through projects with seed 441. Two AI reviewers, Opus and Astra, independently judged whether the functions would usually need the same fixes and whether one shared version would improve the code. Sonnet voted on disagreements. Each judgment needed two votes. We counted matches without a majority as false positives.

## Decision and replay

Before voting, we set three requirements for adding either class or both.

- At least double the estimated number of real copy families. We multiplied each project's family count by its sample's duplicate rate and summed across projects. We estimated 165.8 exact, 76.2 renamed and 106.5 edited families. Only adding both classes met the target, at 2.10 times the exact count.
- Keep false positives in boilerplate below 15% for each new class. Above 30% in any class, we rejected the proposal outright.
- Recommend merging at least half the new pairs. We added this requirement to the original plan because reports should identify changes worth making. Reviewers recommended merging 15 of 80 pairs.

We would defer proposals that missed a target without crossing the rejection threshold. The false positive rates ruled out both classes separately and together, even without the added requirement.

Run `python3 -I tests/acceptance/cr032.py` from the repository root to recompute the decision offline from the [family counts, pairs and votes](near-clones.json).

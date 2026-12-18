# Do language-specific references change the ranking?

Across 15 reserved projects, switching from global v3 to [v3-language](../docs/scoring-v3.md#language-specific-references) changed scores by about half a point to one point on average, depending on the language. The two versions ranked functions in much the same order. The [human comparisons](external-validation.md) found no consistent gain from changing references. We kept v2 as the default and left every review limit in place.

## Holdout results

Each language has three reserved projects. The counts sum across those projects. Each project contributes equally to the other columns. Absolute change averages the distance between the two health scores for each function. Rank agreement uses Spearman correlation within each project.

| Language | Files parsed | Files rejected | Functions retained | V3 health | Language health | Absolute change | Rank agreement |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| JavaScript | 413 | 0 | 2,476 | 82.50 | 83.02 | 0.53 | 0.9997 |
| TypeScript | 563 | 15 | 4,160 | 88.11 | 87.68 | 0.45 | 0.9997 |
| Go | 2,923 | 0 | 19,596 | 81.63 | 82.43 | 1.02 | 0.9988 |
| Python | 358 | 1 | 9,670 | 83.20 | 83.58 | 0.66 | 0.9981 |
| Rust | 168 | 4 | 2,637 | 90.16 | 89.63 | 0.61 | 0.9990 |

The [project report](language-results.json) accounts for 4,734 eligible files. The collector skipped 289 generated files. The parser accepted 4,425 and rejected 20. Of 43,398 functions, 16 had no measured body lines, 1,991 matched training bodies in the same language and 2,852 repeated another body within the same project. We compared the remaining 38,539. These projects have no review labels in this comparison. Agreement between scores says how much a ranking changes when we switch models.

## How the references work

The [exporter](../calibration/language_profiles.py) reads the [v3 training percentiles](v3-scales.json). It checks the source manifest, Cargo lockfile, training project list and original v3 reference hash. The five languages contributed 196,940 functions across 60 training projects. The [reference study](scoring-v3.md#reference-data-and-limitations) weighted functions by body lines within projects and gave projects equal weight within a language.

Global v3 takes the median of six languages' 90th percentiles. The [new profile](../profiles/models-v3-language.json) uses the selected language's own 90th percentile for each of the eleven counts, at least one above baseline. The formula, dimensions and weights stay fixed. For example, one reassignment reaches the Rust reference while eight reach the Go reference. Such a difference can reflect which assignments the collector recognizes or which projects we sampled. It cannot tell us whether the assignment helped a reader.

## Reproduce the comparison

Use the [calibration environment](scoring-v3.md#reproduce-the-results). The first run may download pinned project archives. Run from the repository root.

```sh
cargo build --release --locked --example measure --bin crapy
P=target/calibration/env/bin/python
"$P" calibration/language_profiles.py --check
"$P" calibration/external.py --check
"$P" -m unittest discover -s calibration
"$P" benchmark/run.py --check
```

Omit `--check` on the first Python command to regenerate the language profile and holdout report. Rebuild the binaries after changing the profile. The [parity tests](../calibration/test_language_profiles.py) compare the release CLI with the offline score and each dimension in all five languages. The [CLI tests](../tests/cli.rs) cover extension aliases, mixed directories, unchanged policy decisions and coverage inputs.

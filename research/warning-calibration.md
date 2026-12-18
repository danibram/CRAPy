# Calibrating optional length warnings

The [five-language profile](../profiles/advisory-v2/length.toml) raises the warning limit from 40 to 41 code lines in Go and to 46 in Rust. It keeps 40 in JavaScript, TypeScript and Python. Only functions that pass all review checks can trigger a warning. The default policy still calls for review above 60 lines.

## What changed on new projects

We compared the [original warning](../profiles/advisory-v1/length.toml) with the final profile on 154 warnings with strict AI consensus. We count a warning as a false positive when the panel accepted the function and as useful when it requested a structural change. Reviewers could object to something other than length. These counts measure agreement with AI reviewers. Human validation remains future work.

| Language | Last validation sample | Warn above | False positives before → after | Useful warnings kept |
| --- | --- | ---: | ---: | ---: |
| JavaScript | Follow-up | 40 | 9 → 9 | 18/18 |
| TypeScript | Replication | 40 | 26 → 26 | 16/16 |
| Go | Follow-up | 41 | 26 → 23 | 5/5 |
| Python | Follow-up | 40 | 25 → 25 | 9/9 |
| Rust | First test | 46 | 13 → 9 | 6/7 |
| Total | 19 projects | | 99 → 92 | 54/55 |

The profile removed seven false positives and one useful warning. Go removed one false positive each in Moby, Consul and Loki. Rust removed two in Diesel, one in Bevy and one in Starship. The lost warning was a [44-line body in Starship](https://github.com/starship/starship/blob/v1.22.1/src/config.rs#L190-L238). All three reviewers cited control flow. The [final report](warning-final.json) gives the counts by project, including rejected rules.

We report raw counts from each language's last test on projects outside its fit. We used those tests to decide which rules to publish. The combined result describes that selection and needs a fresh sample to estimate performance after adoption. A single additional lost request would have disqualified Rust. The study sampled existing warnings, so it cannot estimate specificity or sensitivity across all functions. The [review decision audit](quality-audit.md) measures those separately.

## Blind AI reviews

Twelve independent AI subagents submitted 1,260 votes on 420 distinct functions. We assigned three fresh reviewers to each panel. They shared an underlying model, so their errors may correlate. Each reviewer saw the language and source in a separately shuffled order, five functions at a time. We withheld project metadata, thresholds, scores, predictions and other votes. Source text can still reveal a project's identity.

We asked whether the reviewer would request structural changes before accepting the function. Reviewers could accept it, abstain for lack of context or request a change with one primary reason. We excluded behavior, naming and formatting from the question. We required all three submissions, at least two matching decisions and no opposition. We excluded every two-to-one split. Across all panels, 369 functions reached consensus, 50 split and one had too few decisions.

| Archived AI votes | Projects | Warnings | Shorter controls | Consensus on warnings | Consensus overall |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Fit](../calibration/warning-train-votes.jsonl) | 15 | 105 | 15 | 90 | 104/120 |
| [First test](../calibration/warning-test-votes.jsonl) | 15 | 105 | 15 | 92 | 104/120 |
| [Follow-up](../calibration/warning-followup-votes.jsonl) | 12 | 104 | 16 | 92 | 107/120 |
| [TypeScript replication](../calibration/warning-typescript-votes.jsonl) | 4 | 48 | 12 | 42 | 54/60 |

The [first 30 projects](../calibration/warning-study.tsv), [next 12](../calibration/warning-followup.tsv) and [last four](../calibration/warning-typescript.tsv) have pinned versions, roots and archive hashes. We chose popular projects with enough eligible functions. We excluded projects from the earlier corpus, archived review cases and blind panels. We skipped repeated bodies, including matches in the archived cases, the 291-function panel and the 600-function panel. The sample includes successful grammar retries. We capped snippets at 6,500 characters and excluded files ending in `_test.js` or `_test.ts` in addition to the [corpus filters](../calibration/corpus.py).

Each initial project supplied seven passing functions with 41 to 60 code lines and one 16 to 40 line control. The follow-up sampled up to nine warnings per project and filled ten slots with shorter controls. The replication used twelve warnings and three controls per project. Controls helped conceal the sampling boundary. Only agreed warnings counted toward fitting and selection.

## How we chose the limits

We froze the [initial sample and search](warning-sample.json) before voting. For each language we tried one change at a time. We raised the length limit to 42, 44, 46, 48 or 50, or kept 40 and required a minimum cyclomatic complexity of 3, 5 or 7, cognitive complexity of 3, 6 or 9, or nesting of 1 or 2. Length must exceed its limit. Other metrics must reach the minimum.

We chose the fewest false positives while keeping at least 80% of useful warnings. Ties favored more useful warnings, then the recorded search order. Adoption required strictly fewer false positives on separate projects, the same 80% minimum and each decision represented in at least two projects. A failed trial kept the original limit.

The following counts show useful warnings and false positives in that order. Each arrow compares the baseline with the candidate before applying the adoption criteria. The [fit](warning-fit.json) and [first test](warning-results.json) retain the original trials.

| Language | Candidate | Fit | First test | Decision |
| --- | --- | --- | --- | --- |
| JavaScript | Cyclomatic ≥ 3 | 10/7 → 9/2 | 9/9 → 7/7 | Lost too many requests |
| TypeScript | Cyclomatic ≥ 5 | 10/8 → 8/4 | 10/8 → 8/5 | Passed initially |
| Go | Lines > 44 | 7/10 → 6/5 | 7/10 → 4/5 | Lost too many requests |
| Python | Cognitive ≥ 6 | 1/19 → 1/5 | 2/17 → 2/4 | Both requests came from Dash |
| Rust | Lines > 46 | 7/11 → 6/7 | 7/13 → 6/9 | Adopted |

For the three languages that kept 40, we combined the two earlier samples for a [second fit](warning-followup.json), added 41 to the length grid and froze the new choices before voting. The [follow-up](warning-validation.json) used four new projects per language, including [Phaser](https://github.com/phaserjs/phaser), [Loki](https://github.com/grafana/loki) and [Airflow](https://github.com/apache/airflow).

| Language | Candidate | Combined fit | Follow-up | Decision |
| --- | --- | --- | --- | --- |
| JavaScript | Cyclomatic ≥ 3 | 19/16 → 16/9 | 18/9 → 12/7 | Kept 40 |
| Go | Lines > 41 | 14/20 → 14/16 | 5/26 → 5/23 | Adopted |
| Python | Cognitive ≥ 6 | 3/36 → 3/9 | 9/25 → 7/19 | Kept 40 |

### Why TypeScript kept 40

All three false positives removed in the first test came from Angular CLI files ending in `_spec.ts`. The usual filter catches `.spec.ts` and missed that spelling. The candidate made no difference in Jest or Babel. Dropping those five agreed Angular spec warnings leaves no gain in false positives.

After observing that concentration, we froze a [separate replication](warning-typescript.json) with the same rule and adoption criteria. We excluded paths containing a separate test, tests, spec or specs component, including underscore variants. Three new reviewers evaluated [JupyterLab](https://github.com/jupyterlab/jupyterlab), [TinyMCE](https://github.com/tinymce/tinymce), [Excalidraw](https://github.com/excalidraw/excalidraw) and [PixiJS](https://github.com/pixijs/pixijs). The filter cut false positives from 26 to 6 but kept just 10 of 16 useful warnings. We rejected it. The [first](warning-first.toml) and [second](warning-second.toml) profiles preserve the intermediate choices for replay.

## Workload across 46 projects

We counted each nonempty function body once per project using the original corpus filters across the pinned roots. These counts include unlabelled functions and omit 41 files the parser rejected. They measure warning volume only. A reduction in volume does not tell us how many false positives disappeared.

| Language | Parsed files | Functions | Original warnings | Final warnings |
| --- | ---: | ---: | ---: | ---: |
| JavaScript | 4,343/4,347 | 23,780 | 227 | 227 |
| TypeScript | 7,265/7,293 | 52,227 | 492 | 492 |
| Go | 3,481/3,481 | 34,759 | 448 | 404 |
| Python | 3,819/3,819 | 40,184 | 934 | 934 |
| Rust | 2,525/2,534 | 33,605 | 504 | 285 |
| Total | 21,433/21,474 | 184,555 | 2,605 | 2,342 |

## Reproduce the result

Use the [calibration environment](review.md#reproduce-the-study). The final check runs all earlier stages, verifies the frozen samples and votes, recomputes the profiles and counts, and replays all 420 cases against the release CLI on full files. It checks the warnings and requires all other results and exit codes to match the run without warnings.

```sh
P=target/calibration/env/bin/python
cargo build --locked --release --example measure --bin crapy
"$P" -m unittest discover -s calibration
"$P" calibration/warning_typescript.py --check
./target/release/crapy src --config profiles/advisory-v2/length.toml --json
```

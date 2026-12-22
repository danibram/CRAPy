# Validate the CRAPy roadmap

Run these experiments before promoting the corresponding [v0.3 features](v0.3.md) or [later releases](v0.4-v1.0.md). The [roadmap](https://crapy-roadmap-v0-3-wbuv.pages.grok.bot/) supplies the hypotheses and thresholds.

## Record a decision

- [ ] Before each run, freeze the inputs, comparison method, baseline, sample exclusions and thresholds. Record the CRAPy revision, project SHAs, policy, environment and seed. Separate development projects from evaluation projects.
- [ ] Save the command, denominators, raw counts, failures and representative counterexamples in a study under `research/`. Keep private inputs and source excerpts out of published artifacts. Link the study from [the research index](../../research/README.md).
- [ ] Apply rejection criteria first. If neither outcome applies, record an inconclusive result and retain the current behavior. A small pilot can justify another test, not a population-wide claim.

## E1. Choose an agent entry point

Allow one to two days after the PR-2 comparison works. Use the same agent, model version, starting tree, prompt, tests and budget for 15 tasks across TypeScript, Python and Rust. Reset each task between trials. Rotate the order of three modes for 45 runs.

The [E1 study](../../research/e1.md) was inconclusive across [45 runs](../../research/e1.json). The CLI with a Skill stays the default.

The [E1b follow-up](../../research/e1b.md) omitted rule names and repeated the comparison over [45 runs](../../research/e1b.json). The result was also inconclusive.

- [x] Compare MCP, CLI with a Skill, and a `PostToolUse` hook on `Edit` and `Write` with prototype `--format agent` output. Include the evidence line and a short fix hint.
- [x] Count a task as solved only if the target finding disappears, tests pass and no new finding appears. Record setup time, tokens, elapsed time, missed edits and regressions per task. Compare paired outcomes against CLI with a Skill.
- [x] Prefer a mode with at least 15% relative improvement in resolution, or at least 40% lower token use or latency without lower resolution. Reject a mode that adds regressions or loses the gain to setup. For differences below 5% on all measures keep the simpler CLI path. Report counts instead of a relative gain against zero.
- [ ] Test Cursor hooks separately before promising support.

## E2. Distinguish extraction from fragmentation

The [E2 candidate](../../research/fragmentation.md) passed on ten Python tasks. It penalized nine trivial splits, rewarded nine genuine extractions and penalized one genuine extraction. The candidate stays outside the binary.

- [x] Check the base, trivial split and genuine extraction against one oracle per [task](../../benchmark/fragmentation.py). Include the CSV adapter whose caller requires its signature.
- [x] Follow the [benchmark protocol](../../benchmark/README.md#fragmentation-study). Record [all 30 variants](../../research/fragmentation.json) with v2 task loss as the primary comparison and v2 worst health as the secondary comparison.
- [x] Apply the frozen rule. Require at least eight penalties for trivial splits, at least eight improvements for genuine extractions and at most one penalty for a genuine extraction.

## E3. Test whether weak assertions predict surviving mutants

Allow two days once independent mutation reports exist. This experiment does not block report ingestion.

- [ ] Sample 200 tests across three or four repositories, half human-written and half agent-generated with known provenance. Prototype missing assertions, truthiness assertions and mocks that repeat the implementation. Do not equate any pattern with an ineffective test.
- [ ] Link each test to a target function. Deduplicate function-level predictions and exclude ambiguous links with counts. Compare with cargo-mutants or Stryker outcomes without giving the detector those results. Label targets with over 80% line coverage and under 50% mutation score.
- [ ] Require at least 75% precision among flagged targets. Reject if the false-positive rate on human negatives exceeds 25% or the flags show no positive association with survivors. Report the confusion matrix and missing evidence separately.

## E4. Test defaults on new projects

Allow one to two days per round. Start before freezing v0.4 rules. Repeat with the v1.0 candidate before any public launch. These five repositories cover the four requested languages. On 2026-12-20 their names did not occur in `calibration/*.tsv`.

The [first E4 round](../../research/e4.md) blocked promotion for all four candidates. Even if all 20 split votes counted as actionable, the total would reach only 60 of 100. CRAPy parsed 305 of 312 TypeScript files. The two AI reviewers agreed on 40 noise labels, so E4 requires recalibration.

| Language | Repository and revision |
| --- | --- |
| TypeScript | [kysely-org/kysely at ed80b2c](https://github.com/kysely-org/kysely/tree/ed80b2c83e179a1eed486a4a7483a5785eeff776) |
| TypeScript | [unjs/ofetch at 1dbc37f](https://github.com/unjs/ofetch/tree/1dbc37fd1ceab832fc7c90cad81b1091c95ba563) |
| Python | [fastapi/typer at 22c3b59](https://github.com/fastapi/typer/tree/22c3b597b15ea3d154108adaff709ac3de299fcb) |
| Go | [charmbracelet/lipgloss at 86d5f7a](https://github.com/charmbracelet/lipgloss/tree/86d5f7af77b19fd9900cbc6d46ea23dd40ea0d55) |
| Rust | [sharkdp/hyperfine at c516152](https://github.com/sharkdp/hyperfine/tree/c5161524980522320c7d3425e714cc0965a869a5) |

- [ ] Check aliases, forks and duplicated bodies against the [previous audit](../../research/quality-audit.md) and locked corpora. Replace overlaps before collecting labels. Expand to at most ten projects if the sample is too small. Reserve fresh projects for confirmation if the first round changes thresholds.
- [ ] Scan pinned source without executing third-party builds. Freeze the eligible file list before parsing. Compare 0.2.1 defaults, v0.3 and each available candidate separately. Count parsed files over eligible files by language, including rejections in the denominator. Record exclusions and parser adaptations.
- [ ] Sample 100 distinct findings across languages, projects and rules with a recorded seed. Hide which version raised each one. Label each as actionable, noise or parser error. Record a concrete fix or reason and adjudicate disagreements. Report per-rule counts so one noisy rule cannot hide in an average.
- [ ] Require at least 70 actionable findings out of 100 and at least 99% parse success in **each** language. More than 35% noise requires recalibration before launch. Missing either target blocks promotion even if noise stays below 35%.

The [CR-064 recalibration](../../research/recalibration.md) counted functions because several findings can lead to one edit. The first confirmation failed with 60 actionable functions out of 100. After we raised the cognitive complexity limit from 15 to 20, a fresh sample passed with 76 actionable functions, 24 noise labels and at least 99% of files parsed in each language.

## E5. Test near-duplicate detection

Allow one day. Keep the prototype outside the default path.

- [ ] On five projects with documented agent activity, compare existing `--context` groups with normalized AST fingerprints. Test identifier and literal substitutions separately from inserted or deleted statements. A normalized hash alone cannot establish Type-3 similarity.
- [ ] Blindly label deduplicated cross-file pairs, including schemas, tests and getters. Record fan-in and fan-out as context only. Count confirmed duplicates, not all pair combinations in a large group.
- [ ] Require at least twice as many real duplicates as exact matching and below 15% false positives in boilerplate. Reject above 30% false positives in schemas, tests or getters. If the baseline finds none, report absolute counts and extend the sample before claiming a ratio.

## E6. Compare v3 with v2

Allow half a day to one day for replay, not for fresh human judgments.

- [ ] Reproduce the [v3 study](../../research/scoring-v3.md#reproduce-the-results) with `calibration/check_v3.py --check` using the documented interpreter. Fit weights offline. Freeze the candidate before testing it on new projects.
- [ ] Compare four outcomes with the same direction and aggregation as the study. Use Spearman correlation for Java verification errors and reported difficulty. Use average precision for Java long methods and mean project average precision for C# priority. Report pooled C# precision as a sensitivity check, not a fifth vote.
- [ ] Require improvement on at least three outcomes and no regression on Java verification errors. The published correlations are 0.344 for v2 and 0.237 for v3. If the candidate loses, keep v2 and retain v3 for explanation. If it wins, require independent confirmation before changing the default.
- [ ] Keep the [291-function confirmation protocol](../../research/confirmation.md) separate. It has no human votes yet and evaluates review decisions, not those four outcomes. `calibration/confirmation.py --check` verifies consistency, not human agreement.

## E7. Compare CI adoption paths

Allow half a day to one day after PR-2. Use three repositories with existing debt and permission to run the trial.

- [ ] Compare Checks alone, PR comments and a trial `--format sarif` with `crapy-baseline.json`. Test one repository without Code Scanning. Record required permissions, setup time, old findings shown and the location of one deliberate new violation. Check whether a local pre-commit or Lefthook invocation agrees with CI.
- [ ] Bind the trial baseline to the tool version, policy, source revision and scope. Try a stale baseline and require an explicit diagnostic. Do not silently regenerate it from the candidate.
- [ ] Require setup under five minutes, no old-debt alerts and a correct inline annotation on every supported trial. Record Code Scanning permissions separately from PR write permissions. Where SARIF adds no benefit over Checks, keep Checks and do not require a baseline file.

## E8. Measure whether the feedback improves code

Run CR-066 after CR-065 and [E2](#e2-distinguish-extraction-from-fragmentation). E8 leaves the agent recipe tests in [`tests/agents.rs`](../../tests/agents.rs) unchanged.

The [E8 runner](../../benchmark/README.md#e8-feedback-study) rotates four arms. In `none` and `sentence`, `./check` runs only the public tests. Only `sentence` appends "Leave the code you touch easy to maintain." to the common prompt. The `crapy` arm adds CRAPy findings to the test output. The `hints` arm also shows extraction hints.

The primary comparisons are `hints` against `none` and `hints` against `crapy`. Always publish `hints` against `sentence` and `crapy` against `none` alongside them.

- [ ] Before the first run, record the tasks, tests, judging rubric and decision rule. Specify the minimum gain for each primary comparison and how to count test failures, ties and disagreements between judges.
- [ ] Run each task in all four arms for each repetition. Reset the starting tree and agent session each time. Keep the tests, agent, model version and budget the same across arms. Only the check output or the extra sentence may differ.
- [ ] Run the same tests on each final tree. Record every failure. Only code that passes all tests can win.
- [ ] For each task, give two models all pairs of passing solutions in random order. Show the task and final code. Hide the arm, tool output and session history. Have each model independently choose the easier code to maintain or record a tie. Use E2 examples to distinguish useful extraction from fragmentation.
- [ ] Report test results and both judges' blind votes for each pair. Apply the recorded rule and publish the findings even if the hints lose or the result is inconclusive. Claim an improvement for 1.0 only if the hints meet the rule in both primary comparisons.

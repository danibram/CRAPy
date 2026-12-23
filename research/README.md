# Evidence behind the review limits and scores

[Back to CRAPy](../README.md) · [Run the verification checks](quality-audit.md#verification-record) · [Release readiness](readiness.md)

## Five-language audit

The CLI and Rust library use Big Code Analysis and default to `crapy-structural-v2`. V2 scores each function on seven continuous scales. A policy sets the limits for review. You can change those limits without moving the score. Java files and C# methods also receive experimental estimates trained on human assessments.

- JavaScript, TypeScript, Go, Python and Rust pass the [quality audit](quality-audit.md) under the current limits. The parser cleared 99% per language in each of three samples. The review decision met the weighted targets against [strict AI consensus](ai-strict.md) on 573 of 600 functions. TypeScript sensitivity reached 60.13% against a 60% minimum. The [291-function human study](confirmation.md) is a future cross-check.
- The [external pilot input lock](pilot-inputs.md) covers five other projects. The 0.2.1 CLI parsed 305 of 312 TypeScript files, below the 99% target. The pilot has no human labels yet.
- After [E4](e4.md) blocked promotion, we [recalibrated the review limits](recalibration.md) on 429 functions from 30 new projects. AI reviewers called 60 of 100 flagged functions actionable in the first confirmation and 76 of 100 in the second.
- The [release candidate](release-confirmation.md) passed CR-053 on ten held-out projects. AI reviewers called 73 of 100 flagged functions actionable.
- [Optional warnings](advisories.md) let teams try stricter limits without changing the verdict. We [calibrated length warnings](warning-calibration.md) on 46 more projects. In the validation samples, the language profile removed 7 of 99 warnings on functions the AI reviewers accepted and kept 54 of 55 on functions they wanted changed.

## Review decisions

- The [near-copy study](near-clones.md) found that 54% of renamed matches and 52% of edited matches in boilerplate were false positives. CRAPy keeps reporting only exact copies.
- We [withdrew four opt-in rules](rules.md) from 1.0. Three fell short of the actionable warning threshold. The fourth produced only 2 warnings across ten new projects.
- In the [E8 feedback study](feedback.md), two models preferred code written with CRAPy's findings over code written with test results alone on all 12 Python and TypeScript tasks. Adding extraction hints lost 9 of 12 tasks against findings alone. A sentence asking for maintainable code did about as well as the hints.
- [Published human judgments](published-reviews.md) cover method length in JavaScript and Python and review comments across all five languages. Lowering the limit to 40 lines flagged four more JavaScript methods without catching any more that reviewers labeled long.
- [Review decision calibration](review.md) compares 720 functions in JavaScript, TypeScript, Go, Python and Rust against PR decisions and inline comments. The default flagged 90 of 206 functions linked to structural requests. The [follow-up study](review-signals.md) tests extra checks and prepares a blind comparison of 15 pairs in Python and TypeScript.

## Scoring and structure

- The [E2 fragmentation study](fragmentation.md) tested ten Python tasks. The offline candidate penalized nine trivial splits and rewarded nine genuine extractions. It missed a split in the refund calculation and penalized a required CSV adapter.
- [Language-specific scoring](../docs/scoring-v3.md#language-specific-references) uses fixed references for JavaScript, TypeScript, Go, Python and Rust. Try `--health-model v3-language` on a mixed tree. The [holdout study](language-profiles.md) compares 38,539 functions across 15 projects.
- [External validation](external-validation.md) compares all three continuous models with human responses in those five languages. The evidence varies by task. Only six Go samples and three TypeScript pairs qualified.
- [Weights by review question](objectives.md) compares seven human judgments on held-out projects. Try the [Java file estimates](../docs/scoring-v3.md#java-file-estimates) to inspect maintenance difficulty, perceived difficulty and the case for splitting a class.
- [Experimental v3](../docs/scoring-v3.md) explains a function's score through control flow, expressions, local data, size and duplication. It handled both formatting controls in our benchmark. Its [agreement with human judgments](scoring-v3.md) varied by outcome.
- [Experimental metrics](../docs/experimental.md) describe nesting, path counts, expressions, repeated statements and local variables. See the [refactoring benchmark](../benchmark/results.md) and [evaluation against human ratings](candidates.md) for what they add. V3 uses five of these measurements. They leave the default v2 score and all verdicts unchanged.
- [Scoring v2](../docs/scoring.md) explains the formula, the three experimental predictors, validation results and compatibility with v1.
- [Architecture and decisions](../docs/architecture.md) traces a function from source to verdict and explains the migration from Mozilla's engine.

## Datasets and policies

- [Offline calibration](methodology.md) reports measurements of 350,088 functions from 90 projects and a separate study of 397 Java methods with human reviews. For the reviewers' "long method" judgment, counting body lines performed about as well as combining all seven metrics. We kept the default review limits unchanged.
- [Human calibration](human-calibration.md) tests six outcomes across 50 Java methods, 292 Java class files and 2,495 C# methods. The [dataset catalogue](human-datasets.md) explains what reviewers saw. Among 224 C# methods with high or critical long-method severity, 66 met every default structural limit. V1 gave those methods 100 points. V2 separates them without changing the review rules.
- [Language profiles](../profiles/pilot-v1) and a [Java length override](../profiles/mlcq-java-v1/length.toml) let you try the experimental limits with `--config`. One policy applies to all files in that run.

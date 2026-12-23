# How CRAPy reaches a verdict

CRAPy tells a caller such as Devflow whether the supplied code meets fixed structural limits. A developer can run the same check on a single file before the first commit. Tests still need to verify the intended behavior.

[ADR-0001](adr/0001-change-review.md) proposes an opt-in comparison between revisions. The [v0.3 plan](plans/v0.3.md) covers the CLI and agent integration. The [1.0 ticket index](plans/tickets.md) lists dependencies and acceptance tests. The sections below describe the current scanner.

## Runtime boundaries

The Rust library owns the decision. The CLI reads options and renders the result. The normal scan uses the source, one effective policy and any coverage report the caller supplies. It never trains a model or looks up a benchmark.

```text
source → one syntax tree → function measurements ← optional coverage
                               ├─ policy checks → verdict → exit code
                               └─ scoring → health and estimates

verdict + findings + scores + optional context → text or JSON report
```

| Stage | Owner | Responsibility |
| --- | --- | --- |
| Invocation | [main.rs](../src/main.rs) | Read a partial TOML policy, call the library and print text or JSON. |
| Discovery | [lib.rs](../src/lib.rs) | Validate the policy, sort eligible paths, read UTF-8 files and retain scan errors. |
| Parsing | [engine.rs](../src/engine.rs) | Select the grammar, validate the tree, align function nodes with the engine's metric records and retain native output in `files[].bca`. |
| Structural evidence | [syntax.rs](../src/syntax.rs) | Check syntax integrity, inspect each body, track evidence lines and fingerprint branches and function bodies. |
| Experimental measurements | [experimental/mod.rs](../src/experimental/mod.rs) | Observe the body walk and count paths on the same tree. Provide [measurements](experimental.md) for reporting and v3 scoring. |
| Coverage | [coverage.rs](../src/coverage.rs) | Match LCOV and coverage.py lines, Istanbul statements and [Go blocks](../src/coverage/go.rs) to functions. Reject overlapping reports and calculate CRAP. |
| Scoring | [scoring.rs](../src/scoring.rs) | Select v2 or [global or language-specific v3](../src/dimensions.rs), attribute point losses and evaluate the embedded Java and C# models. |
| Java file estimates | [scoring/objectives.rs](../src/scoring/objectives.rs) | Combine file totals and v3 dimensions with [weights fitted per question](../research/objectives.md). Keep ratings at file scope. |
| Decision | [health.rs](../src/health.rs) | Apply the policy to one function and record violations. Retain the v1 calculation for compatibility. |
| Aggregation | [lib.rs](../src/lib.rs) | Combine function results, summarize measured values and decide the run's verdict. |

The scanner reports class cohesion through [cohesion.rs](../src/cohesion.rs). The `--context` flag adds duplicate groups and [JavaScript and TypeScript import analysis](../src/graph.rs) to an already evaluated report. These diagnostics never affect the score or exit code.

## Why the engine changed

Version 0.1 used Mozilla's `rust-code-analysis` plus a separate Go adapter. CRAPy parsed files again to inspect function bodies. The Go adapter lacked Halstead measures and the maintainability index.

Version 0.2 uses [Big Code Analysis](https://github.com/dekobon/big-code-analysis), a fork of Mozilla's engine, as a Rust dependency. It supplies Go metrics and exposes the same Tree-sitter tree to CRAPy. [Cargo.toml](../Cargo.toml) pins both the engine and its AST crate to 2.6.0. Upgrade the pair together and retain [Cargo.lock](../Cargo.lock). Grammar updates can change function boundaries, and a new operator-counting rule can move a function over a limit without a source change.

CRAPy checks for missing or error nodes before it accepts the engine's metrics. A parser can recover enough structure to produce plausible numbers from invalid input. CRAPy also checks tree depth and function ranges. If a check fails, the report names the file and marks the run `unverified`. Other files can still contribute measurements. Inspect `errors` before using a partial report.

### Grammar compatibility

The [compatibility pass](../src/engine/compat.rs) can retry Go, JavaScript, JSX, TypeScript, TSX and Rust. It checks rejected syntax and a few TypeScript expressions that the grammar can mistake for comparisons. It tries one in-memory copy with edits of exactly the same byte length. It accepts that tree only if every edit lands in the expected syntax context and the entire tree passes validation. The file report lists the adaptations in `syntax_adaptations`. In TSX, `<any>x` opens an unclosed JSX element and fails validation. In TypeScript it remains a type assertion.

When a retry replaces code with spaces, CRAPy keeps the [original token and comment ranges](../src/engine/compat/erased.rs). The body walk counts each recovered token at its original position and skips nested functions. These counts determine which bodies qualify for duplicate detection. Fingerprints for branches, statements, bodies and signatures include the recovered tokens in source order. Whitespace between tokens and comments do not affect the comparison. Comment-only lines stay out of the code line count, and the file counts TODO markers once per comment.

| Adaptation | Input | What the parser sees |
| --- | --- | --- |
| `typescript_import_type` | The grammar misreads `import("x")` in a type | An identifier spans the `import` keyword. Spaces replace the arguments and preserve line breaks. |
| `typescript_type_export` | The grammar rejects `type` between `export` and `*` | Four spaces inside a re-export with a source |
| `typescript_variance` | `in`, `out` or `in out` before a type parameter of a class, interface or type alias | Spaces replace each modifier. The parameter name must start at its original byte offset. |
| `typescript_using_name` | TypeScript or TSX uses `using` as a name | A five-byte identifier absent from the file replaces the name. The retry leaves declarations such as `using x = open()` intact. CRAPy restores the original text before measuring the tree. |
| `typescript_call_signatures` | Adjacent generic overloads in a type or interface | A semicolon replaces one indentation byte immediately before a call signature |
| `rust_macro_punctuation` | The grammar rejects a tilde or a trailing dollar sign inside a macro token tree | An at sign as a single punctuation token |
| `rust_macro_spacing` | The grammar rejects a dollar sign separated from an identifier by spaces or tabs in a macro repetition | Move the dollar sign next to the identifier within the same byte range and require a metavariable in a binding or repetition |

CRAPy reads identifiers, source ranges and fingerprint text from the original code. The engine computes native metrics on the accepted tree. Its token categories and Halstead measures can reflect the substitute spelling. The retry cannot validate macro expansion or TypeScript types. Unrelated syntax errors, depth violations and inconsistent ranges still prevent a verdict.

## A decision you can reproduce

Run this from the checkout after [building CRAPy](../README.md#run-it).

```sh
./target/release/crapy examples/mixed/hello.ts --coverage examples/coverage.info --functions
```

The example function `greet` has cyclomatic complexity 2. The LCOV fixture covers its one recorded line. CRAPy computes CRAP 2, structural health 82.00 and a `continue` verdict. Add `max_crap = 1` to a separate policy and pass it with `--config`. The same function now gets a `review` verdict and retains health 82.00. Without coverage, that policy yields `unverified` because CRAPy cannot check the required limit.

The [v2 formula](scoring.md#calculate-a-function-score) combines seven scaled measurements without consulting policy limits. The verdict checks every enabled limit independently. A score cannot override a violation. An unavailable required measure takes precedence over review. At the run level, any scan error or a total of zero recognized functions also yields `unverified`. Averages and percentiles only describe the resulting population.

## What calibration can change

[Offline calibration](../research/methodology.md) investigates which thresholds would flag unusual functions in a reference sample. The [measurement helper](../calibration/measure.rs) calls `crapy::measure_source` to get unscored metrics and a body fingerprint. Use `crapy::analyze` when you need a verdict. The calibration scripts fit thresholds outside the Rust runtime.

The first pilot estimated limits for six languages from 90 projects. A separate experiment tested how well the metrics predicted whether reviewers considered a Java method too long. Body lines alone performed about as well as all seven metrics together. [A follow-up study](../research/human-calibration.md) used comprehension questions, expert class assessments and C# refactoring priorities. It compared the existing penalties to models using the underlying measurements. Most functions in the C# sample had zero penalties, so changing weights could never separate them.

The [offline fitting script](../calibration/weights.py) stores a separate model per outcome in [a research report](../research/human-results.json). [The exporter](../calibration/export_models.py) freezes three regressions and seven structural reference values in [models-v2.json](../profiles/models-v2.json). Rust embeds them at compile time. The C# model uses one function. Java models use one file and never attach a class rating to individual methods. No estimate feeds a gate.

The CLI applies one TOML policy across the scan. Use language-specific policies in separate runs. V2 and [v3](scoring-v3.md) keep their references fixed across policies. V3 reads five additional counts from the existing tree walk. It uses v2 when the grammar lacks that collector and reports the applied model per function. V1 uses policy limits for both the score and the verdict.

For a reproducible check, keep the exact source, any coverage input and the JSON report together. The report records the CRAPy version, engine, grammar per file, health model and effective policy. The [CLI tests](../tests/cli.rs) cover relocation, unrelated violations, duplicate files, parser recovery and optional coverage. Recheck these cases when introducing a candidate policy or upgrading the engine.

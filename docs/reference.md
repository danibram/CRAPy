# CLI and library reference

[Quick start](../README.md#run-it) · [Policy](#configure-a-decision) · [Scoring](#understand-structural-health) · [JSON](#read-the-report) · [Coverage](#add-coverage)

CRAPy checks each function against fixed limits and explains which ones it exceeds. It can evaluate a single source file outside a repository. It reads no Git history, uses no reference corpus and never executes the code under inspection.

Given the same source, language, tool version, health model and policy, a function keeps its structural score when you move the file or change its neighbors. The directory verdict covers every function you asked CRAPy to check. A new violation elsewhere can change that verdict while the original function keeps its result.

## What stays stable

Throughout 1.x, CRAPy keeps existing CLI options, exit codes and JSON fields and preserves their meanings. The default health model stays `crapy-structural-v2`. For the same inputs, policy and parser, `--json` returns the same values except for `version` and the experimental results below.

Minor releases can change measurements in `experimental`, the `v3` and `v3-language` models, and extraction hints under `hints = true`. They can also add JSON fields and change human-readable output. A parser update can change measurements for the same file. Check `engine` for the parser name and version.

Reports write relative paths with the system's separator. On Windows, a path looks like `src\price.ts`, which JSON escapes as `src\\price.ts`.

Public Rust functions and types stay compatible throughout 1.x. You can read fields such as `report.verdict`, but you cannot construct `#[non_exhaustive]` results with struct literals because minor releases can add fields. Use `..Policy::default()` when building a custom `Policy`.

In 1.x, a `match` on `Bound`, `ComparisonSide` or `Measurement` needs no `_` arm because each enum covers all cases.

The [compatibility test](../tests/compatibility.rs) checks CLI options, exit codes and 13 JSON reports against [output from the published 0.2.1 binary](../tests/contracts/cli-0.2.1.json). It uses the [strict policy](migration.md#keep-the-earlier-crapy-limits) to reproduce the 0.2.1 limits.

## Run it

Run these examples from the root of the checkout. Build with Cargo and a C/C++ toolchain for the Tree-sitter grammars. The [toolchain file](../rust-toolchain.toml) pins Rust 1.94.0. Keep the lockfile to reproduce the parser versions.

```sh
cargo build --release --locked
./target/release/crapy examples/Review.cs --explain
./target/release/crapy examples/Review.cs --health-model v3 --explain
./target/release/crapy examples/Shipping.java --health-model v3 --explain
./target/release/crapy examples/mixed --functions
./target/release/crapy examples/mixed --health-model v3-language --explain
./target/release/crapy examples/languages --functions
./target/release/crapy examples/mixed --config examples/policy.toml --json
./target/release/crapy examples/mixed/hello.ts --coverage examples/coverage.info --functions
```

The last command reports cyclomatic complexity 2 and CRAP 2 for `greet`. The example LCOV file records one executed line. That leaves open whether the tests exercised both branches.

The path defaults to the current directory. Use `--explain` to see which measurements reduce a function's score. For a production check, point CRAPy at the production source tree. It includes tests found under that path.

CRAPy uses the available cores to read and analyze files in parallel. It reports files, scan errors and extraction hints in path order. A single file runs on the calling thread.

| Exit | Verdict | What the caller should do |
| --- | --- | --- |
| 0 | `continue` | Proceed to the next check. Passing functions can still have warnings. |
| 1 | `review` | Inspect the findings. At least one function exceeded a blocking limit. |
| 2 | `unverified` | Check the errors. Missing required data, rejected source, invalid input or zero measured functions prevent a decision. |

Errors take precedence over findings. A passing result says nothing about whether the implementation meets its requirements. A function that always returns the wrong constant can pass.

## Compare with a base revision

`crapy <folder> --diff` compares that folder in a Git working tree with the same folder in `HEAD`. Use `--diff=<ref>` to choose another base. You can run the command from any directory in the working tree. CRAPy reads the base from the object database and never fetches or modifies the checkout or index.

`--diff` compares folders. If you pass a file, CRAPy returns `unverified` with exit code 2 and names the folder to compare. For example, run `crapy src/orders --diff` to compare changes in the folder or `crapy src/orders/price.ts` to scan just the file.

`--diff` skips submodules and other nested repositories, including their ignore rules. A Git index entry with mode `160000` marks a submodule even before you initialize it. Listing a folder in `.gitmodules` alone leaves it in the comparison. With `--diff --context`, mentions inside nested repositories and submodules do not count when CRAPy checks for orphan modules. To compare a submodule's code, initialize it and run CRAPy inside it.

You can use `*`, `!*/` and `!*.ts` on separate lines in `.gitignore` or `.ignore` to select TypeScript files. Even when a rule includes `.git`, the comparison and orphan search skip any `.git` directory that contains `HEAD`. If a rule selects a `.git` directory without `HEAD`, the comparison reports an unsafe snapshot path.

With `--json`, the result includes `mode`, `verdict`, `errors`, the full `candidate` report and a `comparison` with both verdicts, errors and metric changes. Paths in the report, changes and churn are relative to the scanned folder.

For JavaScript and TypeScript objects and classes, CRAPy compares `slot() {}`, `'slot'() {}` and `['slot']() {}` under the same name, `slot`. A dynamic key such as `[slot]` keeps its source spelling.

CRAPy reports both `get slot()` and `set slot(v)` as `slot`. It first pairs methods that share a key and the same `static`, `get` or `set` modifiers. If one method with that key remains on each side, CRAPy pairs them too. Adding `static` to a lone method keeps its existing debt. Functions inside a method follow that match.

In `{ slot: { run() {} }, slot }`, the shorthand `slot` defines a second property with the same name, so CRAPy reports edits to `run` as ambiguous. CRAPy skips the prototype setter `__proto__: value` even when you quote the key. It counts `['__proto__']: value`, shorthand `__proto__` and the method `__proto__() {}` as properties.

With `--diff`, CRAPy pairs untouched functions across file renames and line shifts before listing possible matches. If you add a copy of an existing callback, CRAPy checks the copy for new violations and leaves the original out of the list.

When CRAPy cannot pair a touched function with confidence, it checks the candidate as if it were new. If the function meets every applicable limit, no possible match can turn it into a regression. CRAPy lists these candidates and all uncertain base functions in `comparison.unmatched`, even when a base function exceeds a limit. They leave the verdict unchanged.

If the candidate violates a limit as a new function, CRAPy checks whether the violation worsens against every possible base. For example, with a nesting limit of 4 and possible bases at depths 3 and 5, depth 6 triggers `review`. Depth 5 leaves the verdict `unverified` because the deeper base could explain it.

One violation that worsens against every possible base is enough for `review`. CRAPy lists the candidate in `comparison.unmatched` and adds a row to `comparison.changes` for each such violation. The row gives the candidate's measurement and limit with `status: "unmatched"`, `before: null` and `worsened: true`.

An over-limit candidate stays `unverified` if every violation has a possible explanation or if CRAPy has more than 20 possible matches to check. A missing required measurement also blocks the comparison. CRAPy lists the unresolved candidate in both `errors` and `comparison.errors`. These errors and scan errors on either side take precedence over `review`. The report still includes confirmed regressions in other functions.

The CLI with `--json` and the MCP `compare_changes` tool always include `unmatched` in the comparison. The list starts with base functions, then candidate functions, in source order on each side. Each message gives the function's location, name, side, total possible matches and up to three locations on the other side. Text output shows one count when the list has entries and prints each blocking error separately.

```text
Unmatched  2 functions have no certain match in the other revision. This does not affect the verdict. See --json for the list.
Unverified  a.js:1 The unnamed function in the candidate has 2 possible matches in the base at a.js:1, a.js:2.
```

Use `--functions` or `--explain` to print the candidate's function details after the comparison header. With `--context`, the candidate includes the same duplicate groups and module analysis as a scan of the working directory. Closing the output pipe early keeps the verdict's exit code.

By default the exit code follows the candidate verdict, so unchanged debt still returns 1. Add `--ratchet` to opt into the regression exit code: the top-level verdict becomes the comparison verdict, and the envelope `mode` is `ratchet`. A new violation or a larger excess returns 1. Unchanged or reduced debt returns 0. The envelope also carries `churn`. For each changed file it counts the commits that touch its base path among the last 100 first-parent commits ending at the resolved base. It records `inspected` (commits actually read), `shallow`, per-file `commits` and a `hotspots` list sorted by descending count, then path. An added path has zero. Unavailable history is `null` with an entry in `diagnostics`, and such files stay out of `hotspots`. Churn only ranks files: history depth never changes a verdict or exit code. `--ratchet` without `--diff` is a usage error and returns 2. An unverified comparison or candidate scan, an unknown ref or a non-Git path returns 2 in either mode. `cargo crapy` accepts the same options.

### Monorepos

Run CRAPy once per folder with its own `--config`. Each run checks only changes in that folder.

```sh
crapy api --config api/crapy.toml --diff --ratchet
crapy web --config web/crapy.toml --diff --ratchet
```

If you move an unchanged file with existing debt from `api` to `web`, the `web` check counts that debt as new and exits `1`. From the repository root, `crapy . --diff --ratchet` checks both folders under one policy and recognizes the move, so the same debt doesn't count as new.

If the base revision has no functions in a new folder, the comparison returns `unverified`. Scan it without `--diff` or `--ratchet` until the base includes those functions.

## Configure a decision

CRAPy checks maintainability per function. In the [second recalibration round](../research/recalibration.md) across ten new projects, AI models did all the reviews and recommended changes to 76 of 100 functions flagged by these limits.

### Blocking limits

One function above an applicable maximum triggers `review`. A value equal to the maximum passes that check.

| Metric | Default maximum | TOML key |
| --- | ---: | --- |
| Cognitive complexity | 20 | `cognitive` |
| Body lines containing code | 80 | `code_lines`, only when `cognitive` exceeds 5 |
| Control flow nesting | 4 | `nesting` |
| Conditionals with identical branches | 0 | `identical_branches` |

`code_lines_min_cognitive` sets the lowest cognitive complexity at which length blocks. The default is 6. An otherwise passing 81-line function gets a warning at 5 and triggers review at 6. Raising complexity from 5 to 6 also triggers review with `--diff --ratchet` even if the line count stays at 81. Set `code_lines_min_cognitive = 0` to enforce the line limit at any complexity.

### Warning limits

Only functions with a `continue` verdict get numeric warnings. Warnings leave scores, flagged counts and exit codes unchanged.

| Metric | Warn above | TOML key |
| --- | ---: | --- |
| Cognitive complexity | 15 | `cognitive`, through 20 |
| Cyclomatic complexity | 10 | `cyclomatic` |
| Parameters | 5 | `parameters` |
| Boolean operators in one expression | 3 | `max_boolean_operators` |
| Body lines containing code | 80 | `code_lines`, only when `cognitive` is 5 or less |

Pass a partial TOML file with `--config`. To make a warning block, set a top-level limit such as `parameters = 5`. To restore all seven earlier limits, run `crapy src --config examples/strict.toml` with [the strict policy](../examples/strict.toml) or use `Policy::strict()` in Rust.

[The example policy](../examples/policy.toml) lists the defaults and optional limits. You can cap exits, distinct call targets, Halstead volume, Halstead difficulty and CRAP, or require a minimum Visual Studio maintainability index. A requested metric must exist on every measured function. CRAPy rejects unknown keys.

### Try a limit without changing the verdict

The [length profile](../profiles/advisory-v1/length.toml) warns above 40 code lines on passing functions. The blocking limits stay the same. To try it on your code, replace `src` with the path to your project.

```sh
./target/release/crapy src --config profiles/advisory-v1/length.toml
```

An explicit `[warn]` table replaces the built-in warnings for complexity, parameters and boolean operators. Without that table, CRAPy skips any built-in warning at or above its blocking limit. The warning for functions over the line limit but below `code_lines_min_cognitive` still applies even with `warn = {}`.

Use the structural keys in [the example policy](../examples/policy.toml). Each warning limit must be a nonnegative integer below the blocking limit if one exists.

```toml
[warn]
code_lines = 40
```

The [language profile](../profiles/advisory-v2/length.toml) warns above 40 code lines in JavaScript, TypeScript and Python, 41 in Go and 46 in Rust. It covers only these five languages. TSX uses the TypeScript rule.

```sh
./target/release/crapy src --config profiles/advisory-v2/length.toml --json
```

Add a `[length_warnings]` table to customize these rules. An entry replaces only `warn.code_lines` for that language. Unlisted languages keep the global settings. Each entry requires a `code_lines` limit below the review limit. All specified minima must hold. The optional keys `min_cyclomatic`, `min_cognitive` and `min_nesting` cannot exceed the corresponding review limit if one exists.

```toml
[length_warnings]
go = { code_lines = 41 }
rust = { code_lines = 46 }
```

See the [migration guide](migration.md#keep-the-earlier-crapy-limits) for changes to partial policies and Rust `Policy` literals.

## Understand structural health

[CodeLore](https://github.com/emrecdr/codelore) inspired the choice of structural signals. The [v2 scoring code](../src/scoring.rs) scales each measurement against a fixed reference from the offline corpus. Small changes below the policy limits can change the score. Higher scores indicate simpler measured structure. They cannot establish correctness or predict a defect probability.

Try `./target/release/crapy examples/Review.cs --explain`. The function meets the policy and scores 63.55. The output shows each point loss and a separate experimental rating for long-method severity. The [scoring guide](scoring.md) gives the formula and interpretation.

### Read older scores

Pass `--health-model v1` to reproduce the earlier policy-based model. A Rust caller can use `analyze_with_model(root, policy, coverage_path, HealthModel::V1)`. The Rust score field now uses `f64`. Use the report's `health_model` to distinguish score versions.

For each measured value and limit, the `crapy-structural-v1` model computes a penalty between 0 and 100.

```text
excess  = max(0, value - limit)
penalty = min(100, ceil(100 × excess / max(1, limit)))
health  = 100 - ceil(sum of the seven penalties / 7)
```

For example, four boolean operators against a limit of three cost 34 penalty points on that signal. With the other six signals in bounds, health is 95. The default policy warns and the strict policy returns `review`. The six optional limits, including CRAP, affect the verdict separately. A function can score 100 and still need review for low coverage under a CRAP cap.

The report lists each function's structural violations in `smells`. Check `findings` for all violations, including optional limits. The file set, author identities, history, distribution percentiles, duplicate functions and import relationships never enter the formula. The summary describes the run after CRAPy evaluates each function.

## Read the report

The text report shows counts, minima, means, 95th percentiles and maxima, followed by locations and violated limits. Add `--functions` for individual results. Use `--json` for automation.

| JSON field | Contents |
| --- | --- |
| `verdict`, `policy`, `version`, `engine`, `health_model` | Decision, effective limits and versions |
| `errors`, `findings` | Analysis failures and each violation with file, function, line, measured value and bound |
| `hints` | [Extraction hints](#extraction-hints) appear only with `hints = true`. An empty list means no function received a hint. |
| `warnings` | Numeric warnings on passing functions in the same format as findings. |
| `summary` | File and function counts, measured distributions, functions with coverage, duplicate functions and distinct flagged functions |
| `files[].functions` | Per-function verdict, `structural_health`, `smells`, measurements and inclusive line ranges |
| `files[].functions[].experimental` | Candidate measurements on supported grammars in v2 and v3. Use `--explain` for text |
| `files[].functions[].health_points_lost` | V2 and v3 point losses by metric in descending order. Empty lists may be absent |
| `files[].functions[].applied_health_model` | With v3 or v3-language requested, the model used for that function. Check this field for fallback to global v3 or v2 |
| `files[].functions[].health_dimensions` | Five individual scores and their shares of the overall loss when v3 applies |
| `files[].objective_estimates` | Experimental ratings from the combined models for Java files with complete v3 measurements. Use `--explain` for text |
| `files[].estimates`, `files[].functions[].estimates` | Experimental ratings for Java files and C# methods respectively. Each records its model, value, intercept and contributions |
| `files[].bca` | Native Big Code Analysis output, including nested spaces |
| `files[].cohesion` | Explicit receiver members, method pairs that share members, and connected method groups |
| `clones`, `modules` | Optional cross-file context from `--context`. Empty groups may be absent |

With `--json`, policy or coverage errors that stop the scan return `verdict` and `errors`. A comparison also reports the requested `mode`, either `diff` or `ratchet`, even when CRAPy cannot resolve the base revision. A partial report can contain valid measurements alongside errors. Check the top-level verdict before using the results. A Rust caller can use `crapy::analyze(root, policy, coverage_path)` and `Report::exit_code()`.

### Extraction hints

Extraction hints are experimental and off by default. To enable them, set `hints = true` before any table in your policy file and pass it with `--config`. When hints are off, CRAPy skips extraction analysis. JSON scans omit `policy.hints` and `hints`, comparisons omit `comparison.hints` and `candidate.hints`, and MCP `explain_function` omits `hint`.

With hints on, CRAPy prints a hint below the finding when a function exceeds a [blocking limit](#blocking-limits) for cognitive complexity, nesting or length. It supports hints in JavaScript, TypeScript, TSX, Python, Go, Rust, Java, C#, C and C++. Warnings and identical branches alone produce no hint. Hints leave scores, findings, verdicts and exit codes unchanged.

With hints enabled, JSON scans include a `hints` list. With `--diff`, `candidate.hints` covers the full scan and `comparison.hints` covers only functions with a new or worsened violation. The text comparison shows the latter. Each list can be empty. MCP `explain_function` returns `null` in `hint` for an ambiguous function or one without a hint.

In Rust, `Report::hints` is `None` when hints are off. Use `report.hint_for(function)` with a function from that report.

Line numbers start at 1. Ranges include both endpoints. Each measurement object contains `cognitive` for cognitive complexity, `nesting` for maximum control flow depth and `code_lines` for body lines containing code.

| Field in each hint | Meaning |
| --- | --- |
| `file`, `function` | Source path and function name. |
| `line`, `end` | First and last lines of the original function. |
| `measures` | Measurements of the original function. |
| `hotspots` | Up to three nonoverlapping blocks, largest drop first. Each accounts for at least 20% of the original cognitive complexity. The list can be empty. |
| `hotspots[].line`, `hotspots[].end` | Lines of a block that contributes to complexity. The proposed extraction can cover a different range. |
| `hotspots[].cognitive` | Drop in the caller's cognitive complexity when CRAPy replaces this block with a placeholder. |
| `extract` | One proposed extraction, or `null` when the text says "No suitable block to extract." Hotspots can still point to code worth reviewing. |
| `extract.line`, `extract.end` | Lines to move into a helper. |
| `extract.inputs` | Names from the surrounding scope that the block reads, writes or declares `nonlocal` in Python. |
| `extract.outputs` | Names the block defines or writes that the caller may read later, including on another loop iteration. |
| `extract.returns` | If `true`, the block can return early. Preserve that exit in the caller. |
| `extract.remaining` | Measurements of the caller with a placeholder in place of the block. |
| `extract.extracted` | Measurements of the block as a function body on its own. |
| `extract.enough` | If `true`, both measured bodies meet the cognitive, nesting and length limits. If `false`, the caller still exceeds at least one of them. Other rules can still trigger `review`. |

Local function declarations in JavaScript and Python can supply inputs. In Python, a local class or import can also supply an input. For example, `import json as codec` binds `codec`, and `import os.path` binds `os`.

In Python, JavaScript, TypeScript and TSX, `_` can be an input or output. For example, if a Python function runs `from gettext import gettext as _` before the block, a call to `_(message)` inside the block makes `_` an input. CRAPy ignores the Go blank identifier `_` and the Rust wildcard `_`.

A Python `for` target or a JavaScript `var` declared in a loop can be an output if the caller reads it after the loop. JavaScript `let` and `const` declarations in the loop header stay inside the loop.

In JavaScript, TypeScript and TSX, `var i;` inside a loop keeps the previous value. If a block runs `log(i); var i = x;`, CRAPy lists `i` as both an input and an output so the next iteration can read it. If each iteration starts with `var i = 0;`, that initializer replaces the value before the read. The block still needs `i` as an input, but it can omit the output if no later code reads it.

In JavaScript, TypeScript and TSX, a repeated `var` can stay local to the helper. For example, `for (var i = 0; i < n; i++)` sets `i` before the first test. CRAPy omits `i` from both lists if every read in the block follows the initializer and no later code needs the value. It keeps both the input and the output if the caller, a later loop iteration or a closure outside the block can read the result.

In JavaScript, TypeScript and TSX, CRAPy skips a block that needs a `let`, `const` or `class` declared later in an enclosing scope. Even if a closure reads the value later, the caller cannot pass it to the helper yet. CRAPy considers the other candidates. A later function declaration can still supply an input.

CRAPy counts the names a closure reads or changes in the surrounding function. Parameters and local variables hide outer names in the closure body.

JavaScript and TypeScript evaluate defaults at call time. In `(value = total) => value`, the default can read a later change to `total`. Parameter names hide outer names throughout the parameter list, even before initialization. Variables declared in the body do not hide names in defaults. An arrow function inherits `this` and an ordinary function has its own `this`.

In JavaScript, TypeScript and TSX, `class View { value = total; }` reads `total` each time you create an instance. If the proposed block changes `total` after the class definition, CRAPy lists it as an output. Static field initializers, static blocks and computed keys run when you define the class.

Python evaluates defaults in the enclosing scope when it defines the function. In `lambda total=total: total`, the default reads the current outer value. A class body and its method defaults can read earlier class attributes. A bare name in a method body skips the class attributes and can refer to a variable in the enclosing function.

In Python, a closure that declares `nonlocal total` needs an enclosing binding for `total`. A `for total in items:` statement in that closure writes to the enclosing binding. A comprehension such as `[total for total in items]` keeps its own loop variable.

If a closure outside the proposed block reads a name the block changes, CRAPy lists that name as an output. The closure can run after the block even if you defined it earlier.

In JavaScript, TypeScript, TSX and Python, CRAPy skips a block if a closure inside it reads a binding that the caller can change later. For example, if the block saves `() => late` and the caller then sets `late = 3`, passing `late` to a helper would leave the closure with the old value. CRAPy also checks for writes in other closures and on later iterations of an enclosing loop. An immediate read such as `use(late)` still counts as an input.

CRAPy tries at most 20 candidates per function. It takes the longest complete statements that span at least three lines and contain control flow, skipping nested functions. For each candidate, CRAPy measures two versions of the source in memory. One version replaces the statement with `pass` in Python or `;` elsewhere. The other keeps only the statement in the body. Both versions must parse. If keeping the statement leaves the source byte for byte unchanged, CRAPy reuses the original measurements. CRAPy uses no AI model and leaves the file untouched.

The helper must meet all three limits and have at most six inputs and one output. Its own cognitive complexity must reach at least three points and 15% of the original value. CRAPy prefers a proposal that brings both functions within limits. A partial proposal must cut the caller's cognitive complexity by at least five points.

#### Example from `draw`

With `hints = true` in `policy.toml`, run `crapy tests/acceptance/cr064.py --config policy.toml` from the CRAPy checkout.

```text
tests/acceptance/cr064.py:84 draw  cognitive 22.00 (max 20)
  Lines 100-102 contribute 5 cognitive points.
  Extract lines 96-102 with 5 inputs [per_language, queue, queues, seen, taken]. This leaves cognitive 6.
  The caller keeps 14 code lines and nesting 2.
  The block has no outputs and no early return.
  The extracted function has cognitive 12, nesting 3, 7 code lines.
  Both functions meet the cognitive, nesting and length limits. Stop here.
```

Follow a hint only if you can give the helper a meaningful name. CRAPy infers inputs and outputs from names and lexical scope without checking types or tracking aliases. Review both lists and check for mutations and early exits. CRAPy includes `queue` because an earlier loop binds it and the proposed block reassigns it. The [loop in `draw`](../tests/acceptance/cr064.py#L96-L102) changes the queues even though `outputs` is empty. Run the tests and scan the edited code again. Stop splitting when both functions meet the limits.

## Call CRAPy from Rust

Use `Display` to print a `ComparisonError` from `compare_changes`. Read `ChangeReport.errors` for blocking errors and `ChangeReport.unmatched` for nonblocking instances of `ComparisonError::Ambiguous`. In both lists, `total` counts all distinct possible matches. The `candidates` vector holds the first 20 in source order, or all of them when `total` is 20 or less. Use `match_functions` if you need every location.

For a function in `report.files[i].functions`, `report.findings_for(function)` and `report.warnings_for(function)` return `Vec<&Finding>` in the current order of each vector. `report.hint_for(function)` returns `Option<&Hint>`. You can sort, filter or clear the rows. A function from a separate scan of the same source gets empty vectors and no hint.

CRAPy uses a private identity to distinguish functions, even callbacks with the same name on the same line. JSON omits this identity. A finding's `line` can point to evidence inside the function.

Run `cargo add crapy` in your application to use the [published library](https://docs.rs/crapy). For a Rust application next to a CRAPy checkout, add a path dependency to the application's `Cargo.toml`.

```toml
[dependencies]
crapy = { path = "../CRAPy" }
```

This example checks the application's `src` directory and returns the same exit code as the CLI. Replace `None` with `Some(Path::new("coverage/lcov.info"))` to include one coverage report.

```rust
use crapy::{Policy, analyze};
use std::{path::Path, process::ExitCode};

fn main() -> ExitCode {
    match analyze(Path::new("src"), Policy::default(), None) {
        Ok(report) => {
            println!("{}", report.verdict);
            for error in &report.errors {
                eprintln!("{error}");
            }
            ExitCode::from(report.exit_code())
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}
```

## Metrics and scope

[Big Code Analysis 2.6.0](https://docs.rs/big-code-analysis/latest/big_code_analysis/) parses the source. A [compatibility pass](architecture.md#grammar-compatibility) can retry Go, TypeScript, TSX, JavaScript, JSX and Rust files. The CLI reports those adaptations in text and in `files[].syntax_adaptations`. CRAPy validates the tree before accepting metrics and uses that tree for its own measurements. The [engine adapter](../src/engine.rs) uses the matching `big-code-analysis-ast` release for function boundaries and call classification. CRAPy builds without the VCS feature.

Each retry preserves byte offsets and line breaks. CRAPy measures the accepted tree with the original source text.

In TypeScript and TSX, the grammar can read a call like `f<import('./m').Row>(x)` as two comparisons. CRAPy tries a plain name in place of each `import()` and checks where the parser puts it. An imported type adds a dependency and contributes no call. A runtime import counts as a call and adds no dependency. CRAPy retries up to three times to restore runtime calls and check imports inside their arguments. It keeps spaced comparisons such as `x < import('./m').T > (y)` when the original tree recognizes both operators.

An import type requires one string literal. Type arguments can follow the imported name, as in `import('./m').Row<C>`. Putting them on `import` itself makes the file unverified.

A template tag with nested type arguments counts as one call. CRAPy checks the type list and verifies that the tag ends where the list begins. It treats `` sql<Array<Row>>`x` `` and `` sql<Array<Row> >`x` `` as identical when comparing branches. A shift such as `` x >> `1` `` adds no call.

| Adaptation | Syntax |
| --- | --- |
| `go_new_expression` | An expression in `new(f(1))` |
| `go_method_type_parameters` | Type parameters on a method such as `func (a *A) sub[T any](x T)` |
| `rust_parameter_attributes` | Multiple attributes on one parameter |
| `rust_pattern_attributes` | Attributes on fields in a struct pattern |
| `rust_negative_const_argument` | A negative integer in a type argument list such as `C<i8, -10>` |
| `typescript_type_namespace_export` | A type-only namespace re-export such as `export type * as A from "x"` |
| `typescript_export_import` | An exported import assignment such as `export import X = require('./x')` |
| `typescript_import_type` | An `import("x")` that the parser needs help reading as a type |
| `null_in_text` | A null character in a string, template, comment or regular expression |
| `typescript_as_name` | A `let as` declaration the parser reads as a type assertion |
| `typescript_unique_name` | A variable named `unique` after `<` in a comparison |
| `typescript_negative_comparison` | A comparison like `c < -12` before a comma |
| `typescript_in_property` | An `in` or `in?` property after a line without a semicolon |
| `typescript_tagged_template` | Type arguments between a tag and its template |
| `export_attributes` | A re-export with a `with { ... }` clause |
| `typescript_abstract_override` | An abstract field with `override` |
| `jsx_ampersand` | A bare `&` in JSX text or a quoted JSX attribute |

A chain of union types counts as one level toward the syntax tree depth limit of 256.

The [original examples](../examples/mixed) cover C, C++, Go, Java, JavaScript, Python, Rust and TypeScript. [Additional examples](../examples/languages) exercise Bash, C#, Elixir, Groovy, Kotlin, Lua, Objective-C, Perl, PHP, Ruby and Tcl. The CLI uses the engine's extension registry plus `.mts`, `.cts` and `.pyw`. Support for individual syntax constructs varies by grammar. Keep the engine version and each file's `grammar_version` with the results.

- The engine supplies standard and modified cyclomatic complexity, cognitive complexity, arguments, exits, Halstead metrics, maintainability indices, LOC and more. The structural rule uses standard cyclomatic complexity. The optional maintainability rule uses the Visual Studio variant.
- `code_lines` counts each body line with at least one non-comment token, including a brace. CRAPy excludes Python docstrings from `code_lines` only. They still contribute to token counts and body fingerprints. A docstring is a single string literal without interpolation that forms the first statement of a function or class. Plain, raw and Unicode strings qualify. Comments can precede the string.
- `nesting` measures the maximum depth of control flow in the body. An `else if` stays at the depth of the `if` it continues, however long the chain. An `if` inside an `else` block adds a level. A ternary inside another ternary also adds a level.
- CRAPy also counts calls, distinct textual call targets and tokens. The body walk skips nested functions recognized by the engine. A grammar without a named body field may include the signature. Native metrics retain the engine's own scope rules.
- The boolean check counts connected logical operators such as `&&`, `||`, `and` and `or` in recognized expressions. It keeps separate expressions apart. The duplicate-branch check compares the two arms of a single recognized conditional, including syntax structure, identifiers and literals. It ignores comments and whitespace between tokens. Findings point to the expression or first matching conditional. These syntax checks can miss language-specific constructs.
- Class and Rust implementation reports connect methods that share explicit `this.` or `self.` members or reference each other through the receiver. A `large_disconnected` advisory requires at least ten recognized methods and two separate groups that use the receiver. This heuristic can miss implicit member access. It never blocks a function.
- CRAPy collects import statements and counts comments containing `TODO`, `FIXME`, `HACK` or `XXX`.

Earlier [studies](../research/) used the previous definitions of `nesting` and `code_lines`.

Directory scans respect local ignore files and skip hidden entries, unsupported extensions, TypeScript declaration files, `node_modules`, `target`, `dist`, `build`, `coverage`, `vendor` and `__pycache__`. Check the file list when scanning a mixed repository. A grammar can reject valid source. Error or missing nodes, trees deeper than 256 levels and inconsistent function ranges produce `unverified`. Top-level statements outside recognized functions lack individual verdicts.

## Request cross-file context

Add `--context` or call `Report::with_context()` after analysis to include two advisory reports. Neither changes the score, findings or verdict.

- Duplicate detection groups whole function bodies within a language by a BLAKE3 fingerprint of syntax and tokens. It preserves identifiers and literals, includes nested bodies and ignores comments. The default `clone_min_tokens` is 40. Without context, `summary.duplicate_functions` is null.
- JavaScript and TypeScript dependency analysis resolves local relative static imports and re-exports, including type-only edges. It reports fan-in, fan-out, instability and cyclic components. Dynamic imports, package aliases and runtime resolution fall outside this graph.

In TypeScript and TSX, `import X = require('./x')`, `export import X = require('./x')` and `import type X = require('./x')` all add `./x` to `files[].imports`. So do `import('./x').T` in a type and `type X = typeof import('./x')`. CRAPy keeps the dependency even when the parser retries a call such as `original<typeof import('./x')>()`. The list also includes package names, which the graph skips. Runtime calls such as `require('./x')` and `await import('./x')` and namespace aliases such as `import X = Space.Inner` add no dependency.

For relative imports that end in `/` or have `.` or `..` as their last path component, CRAPy looks only for the folder's index. Otherwise it tries files first. If both `pkg.js` and `pkg/index.ts` exist, `./pkg` selects `pkg.js` and `./pkg/` selects `pkg/index.ts`.

### Possible orphan modules

For directory scans, `modules.possible_orphans` lists JavaScript and TypeScript modules that export something and have no incoming graph edge or mention in another project file. Text output prints `Possible orphan` and the path relative to the scanned directory. JSON omits the list when empty. A single-file scan never produces it. This check says nothing about unused functions or other individual exports.

CRAPy recognizes ES exports and assignments to `module.exports` or `exports.name`. It skips files with a shebang, modules named `index` or `main`, and filenames containing `.config.`, `.test.`, `.spec.`, `.stories.` or `.bench.`. It also skips modules under `test`, `tests`, `__tests__`, `e2e`, `scripts`, `bin`, `examples`, `fixtures`, `benchmark`, `benchmarks`, `bench`, `pages`, `routes`, `api` or `app`.

CRAPy searches the enclosing Git repository or, outside Git, the scanned directory. It applies the scan exclusions but reads other text formats too, including HTML, JSON and Vue. It skips binary files and files over 2 MiB. A read failure suppresses the list. A mention anywhere in another file counts, even in a comment. For example, `old-parser.ts` matches `./old-parser.js` but not `old-parser-v2`. Letters, numbers, `_`, `-` and `$` count as part of the name.

For a computed `import()` or `require()`, CRAPy excludes the directory in the fixed path prefix and its descendants. It decodes JavaScript escapes in strings and template literals, so `require(('../rates\/') + name)` protects `../rates/` relative to the caller. If the path has no fixed prefix or CRAPy cannot decode an escape, it protects the caller's directory.

For an absolute prefix, CRAPy follows symlinks before checking whether the directory is inside the project. A prefix that resolves to the project root protects every module. CRAPy ignores prefixes outside the project and keeps checking the rest of the file.

In `require(('../rates/', name))`, the comma discards `'../rates/'`, so CRAPy protects the caller's directory. In `import(('./data.json'), options)`, the comma separates arguments and the module name stays static. Check runtime loading and external consumers before deleting a module.

## Migrate from CRAPy 0.1

Update JSON consumers from `files[].rca` to `files[].bca` and review native field names. Go now uses the same engine as the other languages and includes Halstead and maintainability metrics. Remove `review_clones = true` and `review_cycles = true` from old policy files. CRAPy rejects those settings to avoid silently weakening a previous gate. False values still work. Request `--context` for the reports.

## Add coverage

Pass `--coverage` once per report. The alias `--lcov` also works. Each report must match at least one measured function. Two reports that cover the same source file make the run `unverified`. Rust callers can pass a slice of report paths to `analyze_with_coverages(root, policy, paths, model)`.

| Language | Example report | Counted unit |
| --- | --- | --- |
| JavaScript and TypeScript | Istanbul `coverage-final.json` or LCOV | Statements or lines |
| Go | `go test -coverprofile=go.out` | Statements per block |
| Python | `coverage json -o coverage.json` | Executed and missing lines |
| Rust | LLVM coverage exported as LCOV | Lines |

With `--diff`, `--coverage` applies only to the candidate. Pass `--base-coverage` once per report for the base revision. CRAPy reads each side independently and never infers one side's coverage from the other. A report given as both `--coverage` and `--base-coverage` is an error, as is a base report that matches no measured function. If `max_crap` applies, both scans need complete coverage or the result is `unverified` (exit 2). `--base-coverage` requires `--diff`.

Both sides match paths against the selected working tree folder. For example, when you scan `src`, a report can name `src/f.js` by its absolute path, by `src/f.js` or by `f.js` if that suffix is unique.

For an absolute path, CRAPy first checks the name as written against the files on that side. This keeps base coverage on the original file even if you deleted it or replaced its folder with a symlink. If the name doesn't match, CRAPy resolves symlinks and `..` in the working tree until it finds a match. Two reports on the same side that reach the same file through different paths still make the run `unverified`.

Both sides use the nearest `go.mod` in the working tree for Go imports. On Unix, two hard links to the same report count as one file and cannot cover both sides.

With `max_crap` set, CRAPy compares scores for untouched functions, including anonymous callbacks and functions that share a name. When the usual matching rules leave an untouched function without a match, CRAPy checks its declaration and position in both scans. It uses columns to tell functions on the same line apart. Only a coverage regression can trigger review for an untouched pair.

If both scans measured CRAP and the score rose above the cap or increased further beyond it, `comparison.changes` includes a `crap` row for that function. For example, losing all coverage on a function with cyclomatic complexity 2 raises CRAP from 2 to 6. With `max_crap = 2`, `--ratchet` returns 1.

For a mixed source tree with reports in separate files, run the following command.

```sh
./target/release/crapy src --health-model v3-language --functions \
  --coverage coverage-final.json --coverage go.out \
  --coverage coverage.json --coverage rust.info
```

CRAPy assigns a Go block to its starting line and weights it by its statement count. It accepts `set`, `count` and `atomic`. Repeated observations of one block count once. To resolve import paths it checks the module declaration in the nearest `go.mod`. Python reports use the file-level `executed_lines` and `missing_lines` arrays. Excluded lines and branch counts do not enter the calculation.

CRAPy computes the change risk anti-pattern score using a coverage fraction between zero and one.

```text
CRAP = cyclomatic² × (1 − coverage)³ + cyclomatic
```

LCOV uses distinct recorded lines and combines repeated hits. Istanbul counts statements by starting line, including several statements on the same line. JSON reports percentages separately in `line_coverage` and `statement_coverage`. Nested or same-line functions can share records because the ranges use whole lines. Generate coverage from the exact source under analysis.

CRAPy matches absolute paths or unique relative suffixes. It rejects ambiguous matches, records beyond a file's last line and reports that match no measured function. Missing coverage leaves CRAP at `null`. Setting `max_crap` requires coverage for every measured function.

## Verify changes

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo clippy --locked --all-targets --features mcp -- -D warnings
cargo test --locked --features mcp --bins --test mcp
```

The [five-language checks](../research/quality-audit.md#verification-record) replay the frozen AI decisions and compare the release CLI with and without warnings.

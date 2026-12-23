# CRAPy

Your agent's tests pass. CRAPy tells it when the code is crap.

CRAPy measures each function in a source file or directory and reports the location, value and limit for every violation. Analysis runs locally without executing the source. With a coverage report, it also calculates the CRAP score.

[Documentation](https://github.com/danibram/CRAPy#run-it) · [Use it with a coding agent](https://github.com/danibram/CRAPy#give-it-to-your-agent) · [Live examples](https://github.com/danibram/CRAPy#live-pull-requests) · [Migration from crap4ts](https://github.com/danibram/CRAPy/blob/main/docs/migration.md)

## Install the CLI

Building requires Rust 1.94 or later and C/C++ compilers. [Prebuilt binaries](https://github.com/danibram/CRAPy/releases/latest) are available for macOS, Linux and Windows.

```sh
cargo install crapy --locked
crapy src
crapy src --functions
crapy src --explain
crapy src --json > crapy-report.json
```

The same installation provides `cargo crapy`. Run `cargo crapy src` to check a source directory or `cargo crapy` for the current directory. Both commands accept the same flags and return the same exit codes. The project you check can use any supported language.

To check only what you changed since the last commit, run `crapy . --diff=HEAD --ratchet`.

Use `--coverage` for LCOV, Istanbul JSON, Go coverprofiles or coverage.py JSON.

| Exit code | Verdict | Meaning |
| --- | --- | --- |
| 0 | `continue` | All measured functions pass. Warnings are advisory. |
| 1 | `review` | Inspect the findings for violations. |
| 2 | `unverified` | Check errors for missing data, parse failures or an empty scan. |

## Default limits

CRAPy checks maintainability per function. In the [second recalibration round](https://github.com/danibram/CRAPy/blob/main/research/recalibration.md) across ten new projects, AI models did all the reviews and recommended changes to 76 of 100 functions flagged by these limits.

The default policy triggers `review` for cognitive complexity above 20, nesting deeper than 4 levels or any conditional with identical branches. More than 80 lines of code trigger review only when cognitive complexity exceeds 5. Otherwise, excess length only warns.

On passing functions, CRAPy also warns about cognitive complexity of 16 to 20, cyclomatic complexity above 10, more than 5 parameters or more than 3 boolean operators in one expression.

Use `--config` with a [TOML policy](https://github.com/danibram/CRAPy/blob/main/examples/policy.toml) to change individual limits. To keep the earlier limits, save [`examples/strict.toml`](https://github.com/danibram/CRAPy/blob/main/examples/strict.toml) at that path and run `crapy src --config examples/strict.toml`. In the Rust example below, use `Policy::strict()` in place of `Policy::default()`.

## Use the Rust library

```sh
cargo add crapy
```

```rust
use crapy::{Policy, analyze};
use std::path::Path;

fn main() -> Result<(), String> {
    let report = analyze(Path::new("src"), Policy::default(), None)?;
    println!("{} (exit {})", report.verdict, report.exit_code());
    for finding in &report.findings {
        println!("{}:{} {}", finding.file, finding.line, finding.metric);
    }
    for error in &report.errors {
        eprintln!("{error}");
    }
    Ok(())
}
```

JavaScript, TypeScript, Go, Python and Rust have [dedicated validation studies](https://github.com/danibram/CRAPy/blob/main/research/quality-audit.md). The structural score measures complexity. Passing the policy cannot establish correctness.

[MIT license](https://github.com/danibram/CRAPy/blob/main/LICENSE)

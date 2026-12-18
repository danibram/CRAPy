# CRAPy

CRAPy checks the structure of each function in a source file or directory. It reports the location, measured value and limit for every violation. Analysis runs locally without executing the source or reading Git history. With a coverage report, it also calculates the CRAP score.

[Documentation](https://github.com/danibram/CRAPy#run-it) · [Live examples](https://github.com/danibram/CRAPy#live-pull-requests) · [Migration from crap4ts](https://github.com/danibram/CRAPy/blob/main/docs/migration.md)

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

The default policy checks cyclomatic and cognitive complexity, parameter count, code lines, nesting, boolean expressions and identical branches. Use `--config` with a [TOML policy](https://github.com/danibram/CRAPy/blob/main/examples/policy.toml) to change a limit. Use `--coverage` for LCOV, Istanbul JSON, Go coverprofiles or coverage.py JSON.

| Exit code | Verdict | Meaning |
| --- | --- | --- |
| 0 | `continue` | All measured functions pass. Warnings are advisory. |
| 1 | `review` | Inspect the findings for violations. |
| 2 | `unverified` | Check errors for missing data, parse failures or an empty scan. |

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

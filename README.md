# CRAPy

[Guía en español](docs/es.md) · [CLI reference](docs/reference.md) · [Migrating from crap4ts](docs/migration.md) · [Research](research/README.md)

CRAPy is a Rust CLI and library that tells you **which functions need review, where to look and which limit they exceeded**. Point it at a file or directory. It reads source locally, without running your code, tests or build. Add a coverage report to calculate the CRAP score for each function.

**CRAPy supersedes [crap4ts](https://github.com/danibram/crap4ts).** If your CI blocks only regressions against `main`, [read the migration guide](docs/migration.md) first. CRAPy checks every function in the selected path, including existing code.

## Run it

On macOS or Linux, the [installer](install.sh) downloads the matching GitHub release, verifies its SHA-256 checksum and installs the executable in `~/.local/bin`. You can run CRAPy without Rust.

```sh
curl -fsSLo install-crapy.sh https://raw.githubusercontent.com/danibram/CRAPy/main/install.sh
sh install-crapy.sh
export PATH="$HOME/.local/bin:$PATH"
crapy --version
```

For Windows or manual installation, download the archive for your machine from the [latest GitHub release](https://github.com/danibram/CRAPy/releases/latest). Extract it and put `crapy` or `crapy.exe` on your `PATH`. See [installation and checksum verification](docs/releases.md) for PowerShell commands and version pinning.

| System | Archive ending |
| --- | --- |
| macOS, Apple silicon | `aarch64-apple-darwin.tar.gz` |
| macOS, Intel | `x86_64-apple-darwin.tar.gz` |
| Linux, x86-64 | `x86_64-unknown-linux-gnu.tar.gz` |
| Linux, ARM64 | `aarch64-unknown-linux-gnu.tar.gz` |
| Windows, x64 | `x86_64-pc-windows-msvc.zip` |

```sh
crapy --version
crapy src --functions
```

### Build from source and try the examples

Install [Rust with rustup](https://rustup.rs/) and a C/C++ compiler for the Tree-sitter grammars. The checkout pins Rust 1.94.0. On macOS, the Xcode Command Line Tools provide the compilers. On Ubuntu, install `build-essential`.

```sh
git clone https://github.com/danibram/CRAPy.git
cd CRAPy
cargo install --path . --locked
crapy examples/mixed --functions
```

The example scans eight files and passes. If your shell cannot find `crapy`, add Cargo's bin directory to your `PATH`, usually `$HOME/.cargo/bin`. To run without installing, use `cargo run --locked --release -- examples/mixed --functions`.

## See a finding and fix it

In [shipping.ts](examples/review/shipping.ts), express shipping costs exactly the same as standard shipping. Both branches return the same expression.

```sh
crapy examples/review/shipping.ts --explain
```

The command exits with code 1. The first and last lines of the report identify the decision and the line to inspect.

```text
CRAPy  REVIEW   1 files   1 functions   1 flagged
…
examples/review/shipping.ts:2 shippingCost  identical_branches 1.00 (max 0)
```

Suppose express shipping should cost a flat 10. The [revised function](examples/review/shipping-fixed.ts) returns that amount before calculating the standard rate. Try it with `crapy examples/review/shipping-fixed.ts --functions`. The verdict changes to `continue`. Tests still need to establish that 10 is the right price.

## Live pull requests

These six drafts stay open as working examples. Each PR includes the before and after reports, a diff and commands to reproduce the result. The [GitHub Actions check](.github/workflows/demo.yml) returns the CLI exit code. The three red checks are intentional.

| Pull request | What changes | Result |
| --- | --- | --- |
| [#1 · TypeScript](https://github.com/danibram/CRAPy/pull/1) | Fix identical shipping branches and raise structural health from 64.68 to 76.13 | `continue` |
| [#2 · JavaScript](https://github.com/danibram/CRAPy/pull/2) | Lose coverage without editing the function. CRAP rises from 3 to 12 against a cap of 10 | `review` |
| [#3 · Go](https://github.com/danibram/CRAPy/pull/3) | Add free shipping and cross an advisory complexity limit | `continue` with a warning |
| [#4 · Python](https://github.com/danibram/CRAPy/pull/4) | Pass six arguments to a function with a five-parameter limit | `review` |
| [#5 · Rust](https://github.com/danibram/CRAPy/pull/5) | Add a function missing from the required coverage report | `unverified` |
| [#6 · TypeScript](https://github.com/danibram/CRAPy/pull/6) | Move a shared tax rate and introduce a circular import | `continue` with a cycle in `--context` |

The [example runner](examples/pull-requests/README.md) scans one snapshot at a time. The PR descriptions compare two separate scans.

## Check your project

Run these commands from your project directory. Replace `src` with the path you want to check. The default is the current directory. Tests under that path count too.

| Task | Command |
| --- | --- |
| Find violations | `crapy src` |
| List functions, metrics and scores | `crapy src --functions` |
| Explain each score | `crapy src --explain` |
| Find duplicate bodies and JS/TS import cycles | `crapy src --context` |
| Include test coverage | `crapy src --coverage coverage/lcov.info --functions` |
| Save the machine-readable report | `crapy src --json > crapy-report.json` |
| See every option | `crapy --help` |

JavaScript, TypeScript including TSX, Go, Python and Rust have [dedicated validation studies](research/quality-audit.md). The [language examples](docs/reference.md#metrics-and-scope) cover 14 more languages, including C, C++, C#, Java, PHP and Ruby. Grammar support varies.

## Decide what should block CI

| Exit | Verdict | Meaning |
| ---: | --- | --- |
| 0 | `continue` | All measured functions meet the configured limits. Optional warnings can still appear. |
| 1 | `review` | At least one function exceeded a limit. Inspect `findings`. |
| 2 | `unverified` | CRAPy could not complete the check. Inspect `errors`, including missing coverage or a path with no measurable functions. |

Errors take precedence over findings. In CI, keep the process exit code when you save the JSON report. The [migration guide](docs/migration.md#run-in-ci) includes a shell step that distinguishes review requests from incomplete scans.

The default policy allows cyclomatic complexity up to 10, cognitive complexity up to 15, 5 parameters, 60 code lines, nesting depth 4 and 3 boolean operators in one expression. It flags any conditional with identical branches. A value equal to its limit passes.

To override the defaults, save a partial policy as `crapy.toml` and pass it explicitly with `crapy src --config crapy.toml`.

```toml
parameters = 4
code_lines = 60

[warn]
code_lines = 40
```

A passing function with 41 to 60 code lines now gets a warning. A function with 61 lines or 5 parameters triggers review. Warnings leave the verdict and score unchanged.

To see a warning in the checkout, run `crapy examples/review/shipping-fixed.ts --config examples/advisory.toml`. Its complexity of 3 exceeds the example's advisory limit of 2. The command still exits with code 0.

Try the [calibrated profile](profiles/advisory-v2/length.toml) from this checkout with `crapy examples/mixed --config profiles/advisory-v2/length.toml`. It warns above 40 code lines in JavaScript, TypeScript and Python, 41 in Go and 46 in Rust. See the [policy reference](docs/reference.md#configure-a-decision) for the other checks.

## Read the scores

- **Structural health** ranges from 0 to 100. Higher values indicate simpler structure under the selected model. The default v2 model uses fixed scales. Changing a review limit can change the verdict while the score stays the same.
- **CRAP** combines cyclomatic complexity with test coverage. Higher values indicate more complexity with less coverage. Without matching coverage, CRAP appears as `n/a` in text and `null` in JSON. Set `max_crap` in the top level of the policy to enforce a limit and require coverage for every measured function.

From the checkout, try `crapy examples/mixed/hello.ts --coverage examples/coverage.info --functions`. The sample has complexity 2, CRAP 2.00 and structural health 82.00/100. The LCOV file records one executed line. That alone cannot tell you whether both branches ran.

CRAPy reads LCOV, Istanbul JSON, Go coverprofiles and coverage.py JSON. [Coverage matching and the formula](docs/reference.md#add-coverage) explain how to combine reports.

## Documentation and evidence

| Guide | What it covers |
| --- | --- |
| [Migration from crap4ts](docs/migration.md) | CLI changes, coverage, policy and CI rollout |
| [CLI reference](docs/reference.md) and [Rust example](docs/reference.md#call-crapy-from-rust) | Flags, JSON fields, library calls, file selection and limitations |
| [Scoring v2](docs/scoring.md) and [experimental v3](docs/scoring-v3.md) | How CRAPy calculates and explains health |
| [Architecture](docs/architecture.md) | Parsing, measurement, policy and compatibility |
| [Studies](research/README.md) and [refactoring benchmark](benchmark/README.md) | Datasets, methods, results and reproduction commands |

The [warning study](research/warning-calibration.md) covered 46 projects. On the final validation samples, the optional profile removed 7 of 99 warnings on functions the reviewers accepted and kept 54 of 55 on functions they wanted changed. Twelve blind AI reviewers supplied the votes. They shared a model and may share biases. Independent human validation remains future work.

## Development

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

The [full verification procedure](research/quality-audit.md#verification-record) also checks the calibration data. The CLI works offline once built.

## License

[MIT](LICENSE)

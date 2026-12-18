# CRAPy

Catch tangled control flow, oversized functions and repeated branches before you merge. CRAPy shows the **file, line and rule** in your terminal or pull request. Add a coverage report to spot complex code your tests barely touch.

[Guía en español](docs/es.md) · [GitHub Actions](#use-in-github-actions) · [Live examples](#live-pull-requests) · [CLI reference](docs/reference.md)

## Run it

Install [CRAPy](https://crates.io/crates/crapy) once with Cargo. Run it in any project.

```sh
cargo install crapy --locked
crapy src
```

Prefer a Cargo subcommand? The same installation gives you **`cargo crapy src`**. Both commands work in projects without a `Cargo.toml`. Omit `src` to check the current directory.

**No Rust installed?** Download a [prebuilt binary for macOS, Linux or Windows](https://github.com/danibram/CRAPy/releases/latest) or follow the [installation guide](docs/releases.md).

## Read a finding

The [shipping example](examples/review/shipping.ts) charges the same price in both branches of a conditional. CRAPy points to the line that makes the decision.

```text
CRAPy  REVIEW   1 files   1 functions   1 flagged
…
examples/review/shipping.ts:2 shippingCost  identical_branches 1.00 (max 0)
```

Open line 2 and check whether express shipping should cost more. The [revised function](examples/review/shipping-fixed.ts) charges a flat fee for express orders and passes the check. [See the change in PR #1](https://github.com/danibram/CRAPy/pull/1).

| What you want to see | Command |
| --- | --- |
| Findings in one file | `crapy src/orders.ts` |
| Every function and its score | `crapy src --functions` |
| Why a function lost points | `crapy src --explain` |
| Duplicate bodies and JS/TS import cycles | `crapy src --context` |
| CRAP scores using test coverage | `crapy src --coverage coverage/lcov.info --functions` |
| A report for automation | `crapy src --json > report.json` |
| All options | `crapy --help` |

CRAPy checks complexity, parameters, length, nesting, boolean expressions and identical branches. Structural health ranges from 0 to 100. Higher scores indicate simpler structure. The optional CRAP score combines complexity with test coverage. [Coverage formats](docs/reference.md#add-coverage) include LCOV, Istanbul JSON, Go coverprofiles and coverage.py JSON.

## Use in GitHub Actions

Save this as `.github/workflows/crapy.yml`. Change `src` to the directory you want to check. The action downloads the matching binary, verifies its checksum and adds annotations and a job summary. Your runner needs no Rust installation.

```yaml
name: CRAPy
on: pull_request
permissions:
  contents: read

jobs:
  review:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v6
      - uses: danibram/CRAPy@v0.2.1
        with:
          path: src
```

The check covers every function in the selected path, including unchanged code. For a gradual rollout, set `fail-on-review: false` under `with`. [Migration guide](docs/migration.md) · [Action options and outputs](docs/action.md)

| Exit | Verdict | What to do |
| ---: | --- | --- |
| 0 | `continue` | Proceed. Optional warnings can still appear. |
| 1 | `review` | Check the findings. At least one function exceeded a limit. |
| 2 | `unverified` | Check the errors. The scan was incomplete or found no functions. |

## Set your own limits

Save a partial policy as `crapy.toml` and run `crapy src --config crapy.toml`.

```toml
parameters = 4

[warn]
code_lines = 40
```

Five parameters now trigger review. A passing function over 40 code lines gets a warning. The default review limit stays at 60 lines. [All policy settings](docs/reference.md#configure-a-decision) · [Optional five-language profile](profiles/advisory-v2/length.toml)

## Live pull requests

These [six demo PRs](https://github.com/danibram/CRAPy/pulls?q=is%3Apr+is%3Aopen+label%3Ademo) include before and after reports and commands to reproduce each result. The three red checks intentionally demonstrate exit codes 1 and 2.

| Example | What changes | Result |
| --- | --- | --- |
| [#1 · TypeScript](https://github.com/danibram/CRAPy/pull/1) | Fix identical shipping branches | Pass |
| [#2 · JavaScript](https://github.com/danibram/CRAPy/pull/2) | Lose coverage. CRAP rises from 3 to 12 against a cap of 10 | Review |
| [#3 · Go](https://github.com/danibram/CRAPy/pull/3) | Add free shipping and cross an advisory complexity limit | Pass with a warning |
| [#4 · Python](https://github.com/danibram/CRAPy/pull/4) | Add a sixth parameter | Review |
| [#5 · Rust](https://github.com/danibram/CRAPy/pull/5) | Add a function missing from the required coverage report | Unverified |
| [#6 · TypeScript](https://github.com/danibram/CRAPy/pull/6) | Introduce a circular import | Pass with context |

## Learn more

JavaScript, TypeScript, Go, Python and Rust have [dedicated validation studies](research/quality-audit.md). The review audit uses blind AI consensus. Independent human validation remains future work. See the [language examples and limitations](docs/reference.md#metrics-and-scope) for 14 other languages.

CRAPy supersedes [crap4ts](https://github.com/danibram/crap4ts). [Compare their CI behavior](docs/migration.md).

[Build from source](docs/reference.md#run-it) · [Rust library](docs/reference.md#call-crapy-from-rust) · [Scoring](docs/scoring.md) · [Studies](research/README.md) · [MIT license](LICENSE)

# CRAPy

Catch tangled control flow, oversized functions and repeated branches before you merge. CRAPy shows the **file, line and rule** in your terminal or pull request. Add a coverage report to spot complex code your tests barely touch.

[Guía en español](docs/es.md) · [GitHub Actions](#use-in-github-actions) · [Live examples](#live-pull-requests) · [CLI reference](docs/reference.md)

## Run it

On macOS or Linux with glibc, you can install CRAPy without Rust. The installer checks the archive's SHA-256 checksum before installing the latest release in `$HOME/.local/bin`.

```sh
curl -fsSL https://raw.githubusercontent.com/danibram/CRAPy/main/install.sh | sh
export PATH="$HOME/.local/bin:$PATH"
crapy --version
```

Add the `export` line to your shell profile so new terminals can find `crapy`. On Windows, follow the [PowerShell instructions](docs/releases.md#windows-x64).

Run this from your project directory. Replace `src` with the path you want to check, or omit it to scan the current directory.

```sh
crapy src
```

### Pin the installer and version for CI

Run the `curl` command on its own and review `install-crapy.sh` before adding this block to CI. The URL pins the installer to a specific commit. The `sh` command selects CRAPy `v0.2.1`.

```sh
set -e
curl -fsSLo install-crapy.sh https://raw.githubusercontent.com/danibram/CRAPy/97e2977b4b37af4ff657515ba1e1958c2985fb4b/install.sh
sh install-crapy.sh v0.2.1
export PATH="$HOME/.local/bin:$PATH"
crapy --version
```

### Install with Cargo

If you have Rust and C/C++ compilers, you can build the [published crate](https://crates.io/crates/crapy).

```sh
cargo install crapy --locked
```

With Cargo, you can also run `cargo crapy src` in projects without a `Cargo.toml`. See the [installation guide](docs/releases.md) for build requirements and other install options.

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

### Read an extraction hint

Run `cargo run --locked -- tests/acceptance/cr064.py` from the CRAPy checkout. The report includes this hint for [`draw`](tests/acceptance/cr064.py#L84-L105).

```text
tests/acceptance/cr064.py:84 draw  cognitive 22.00 (max 20)
  Lines 100-102 contribute 5 cognitive points.
  Extract lines 97-102 with 4 inputs [per_language, queues, seen, taken]. This leaves cognitive 9.
  The caller keeps 15 code lines and nesting 2.
  The block has no outputs and no early return.
  The extracted function has cognitive 7, nesting 2, 6 code lines.
  Both functions meet the cognitive, nesting and length limits. Stop here.
```

Lines 100 to 102 account for five points. CRAPy suggests moving the [whole loop](tests/acceptance/cr064.py#L97-L102) into a helper. That would leave `draw` at 9 points, down from 22.

Only extract a block if you can name what it does. Here, `take_one_per_project` fits. Check the [inputs and outputs](docs/reference.md#extraction-hints) first. Even with "no outputs", the loop removes items from the queues and updates `seen` and `taken` in place. Preserve those changes, run the tests and scan again. Stop splitting once both functions meet the limits.

## Use in GitHub Actions

CRAPy comments on functions that need review. In [PR #2](https://github.com/danibram/CRAPy/pull/2), the [first check](https://github.com/danibram/CRAPy/pull/2#issuecomment-7838257669) flagged `discount`. After three new test cases, the [next comment](https://github.com/danibram/CRAPy/pull/2#issuecomment-7838296875) showed how the score changed.

![PR #2 passed the CRAPy check. The CRAP score for discount fell from 12 to 3 as line coverage rose from 0% to 100%.](docs/images/discount.png)

Save this workflow as `.github/workflows/crapy.yml`. Change `src` to the directory you want to check.

```yaml
name: CRAPy
on: pull_request
permissions:
  contents: read
  pull-requests: write

jobs:
  review:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v6
        with:
          persist-credentials: false
      - uses: danibram/CRAPy@action-v1.1.0
        with:
          path: src
          comment: per-commit
```

Use `comment: true` to update a single comment. For checks only, omit `comment` and `pull-requests: write`. PRs from forks get checks only.

The check covers every function in the selected path, including unchanged code. For a gradual rollout, set `fail-on-review: false` under `with`. [Migration guide](docs/migration.md) · [Action options and outputs](docs/action.md)

| Exit | Verdict | What to do |
| ---: | --- | --- |
| 0 | `continue` | Proceed. Passing functions can still have warnings. |
| 1 | `review` | Check the findings. At least one function exceeded a blocking limit. |
| 2 | `unverified` | Check the errors. The scan was incomplete or found no functions. |

## Default limits

CRAPy checks maintainability one function at a time. By default, any of these conditions triggers `review` and exit code 1.

- Cognitive complexity exceeds 20.
- The body has more than 80 lines of code and cognitive complexity exceeds 5.
- Control flow nests more than 4 levels deep.
- A conditional has identical branches.

On passing functions, CRAPy warns about cognitive complexity of 16 to 20, cyclomatic complexity above 10, more than 5 parameters or more than 3 boolean operators in one expression. It also warns above 80 lines when cognitive complexity is 5 or less. Warnings leave the exit code unchanged.

In the [second recalibration round](https://github.com/danibram/CRAPy/blob/main/research/recalibration.md) across ten new projects, AI models did all the reviews and recommended changes to 76 of 100 functions flagged by these limits.

To keep the earlier limits, save [`examples/strict.toml`](examples/strict.toml) in your project and run `crapy src --config examples/strict.toml`. In Rust, use `Policy::strict()`.

## Set your own limits

Save a partial policy as `crapy.toml` and run `crapy src --config crapy.toml`.

```toml
parameters = 4

[warn]
code_lines = 40
```

Five parameters now trigger review. The `[warn]` table replaces the built-in warning list. Passing functions get a warning above 40 code lines. Length still blocks only above 80 lines when cognitive complexity exceeds 5.

[All policy settings](docs/reference.md#configure-a-decision) · [Optional five-language profile](profiles/advisory-v2/length.toml)

## Live pull requests

Follow each [demo PR](https://github.com/danibram/CRAPy/pulls?q=is%3Apr+is%3Aopen+label%3Ademo) from the first bot comment through the fix to the passing report. Go shows a nonblocking warning. The import cycle is informational.

| PR | First report | Code change | Final report |
| --- | --- | --- | --- |
| [#1 · TypeScript](https://github.com/danibram/CRAPy/pull/1) | [Identical pickup and delivery prices](https://github.com/danibram/CRAPy/pull/1#issuecomment-7838257710) | [Make pickup free](https://github.com/danibram/CRAPy/commit/4b95c0a679e219dac391839a0ead8cadd330d42c) | [No duplicate branches](https://github.com/danibram/CRAPy/pull/1#issuecomment-7838297577) |
| [#2 · JavaScript](https://github.com/danibram/CRAPy/pull/2) | [CRAP 12, limit 10](https://github.com/danibram/CRAPy/pull/2#issuecomment-7838257669) | [Test all three discounts](https://github.com/danibram/CRAPy/commit/d3a72f800d7c3c2aee78ee42948c3d91007c3d7d) | [CRAP 3](https://github.com/danibram/CRAPy/pull/2#issuecomment-7838296875) |
| [#3 · Go](https://github.com/danibram/CRAPy/pull/3) | [Complexity 3, warning above 2](https://github.com/danibram/CRAPy/pull/3#issuecomment-7838255677) | [Extract standard pricing](https://github.com/danibram/CRAPy/commit/f15ac3af7a4ba96065cbd99cb3f40c01b52d91a8) | [No warnings](https://github.com/danibram/CRAPy/pull/3#issuecomment-7838297091) |
| [#4 · Python](https://github.com/danibram/CRAPy/pull/4) | [6 parameters, limit 5](https://github.com/danibram/CRAPy/pull/4#issuecomment-7838256289) | [Group address fields](https://github.com/danibram/CRAPy/commit/803a4a9d3ec3287a77d73da8fc7274ca20f370fc) | [4 parameters](https://github.com/danibram/CRAPy/pull/4#issuecomment-7838296341) |
| [#5 · Rust](https://github.com/danibram/CRAPy/pull/5) | [Missing coverage for `can_ship`](https://github.com/danibram/CRAPy/pull/5#issuecomment-7838255854) | [Test reserved stock](https://github.com/danibram/CRAPy/commit/2284aeb25555f84cea1ee03d865b6fe4ce52d02a) | [CRAP 1 for both functions](https://github.com/danibram/CRAPy/pull/5#issuecomment-7838299088) |
| [#6 · TypeScript](https://github.com/danibram/CRAPy/pull/6) | [Import cycle](https://github.com/danibram/CRAPy/pull/6#issuecomment-7838256262) | [Move the tax rate](https://github.com/danibram/CRAPy/commit/3e7b412e923505f84ca18d20fb4e106cd769e5df) | [No cycles](https://github.com/danibram/CRAPy/pull/6#issuecomment-7838297509) |

## Learn more

JavaScript, TypeScript, Go, Python and Rust have [dedicated validation studies](research/quality-audit.md). The review audit uses blind AI consensus. Independent human validation remains future work. See the [language examples and limitations](docs/reference.md#metrics-and-scope) for 14 other languages.

CRAPy supersedes [crap4ts](https://github.com/danibram/crap4ts). [Compare their CI behavior](docs/migration.md).

[Build from source](docs/reference.md#run-it) · [Rust library](docs/reference.md#call-crapy-from-rust) · [Scoring](docs/scoring.md) · [Studies](research/README.md) · [MIT license](LICENSE)

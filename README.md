# CRAPy

**Your agent's tests pass. CRAPy tells it when the code is crap.**

A coding agent stops when the tests go green. The 60-line function it just made worse stays there for you to find in review. CRAPy points the agent at it first, with a file, a line, a number and a limit, and returns exit code 1 until it is fixed.

[Give it to your agent](#give-it-to-your-agent) · [Run it yourself](#run-it) · [Pull requests](#use-in-github-actions) · [Everything it does](docs/features.md) · [Guía en español](docs/es.md)

## Does it work?

We gave Claude Sonnet 5.6 the same 12 changes to make in Python and TypeScript files, with and without CRAPy's findings in the check script it ran. It tried each one three times per setup, 36 runs with each. Every run passed every test.

| | Tests only | Tests and CRAPy |
| --- | ---: | ---: |
| Left a function over the complexity limit | 33 of 36 | **0 of 36** |
| Median complexity of the worst function | 29.5 | **9** |
| Tasks won in blind review by two other models | 0 of 12 | **12 of 12** |
| Average cost per run | $0.08 | $0.10 |

One of those changes adds `-word` exclusions to a museum search. Both versions work.

| `searchGallery` | Before | Tests only | Tests and CRAPy |
| --- | ---: | ---: | ---: |
| Lines of code | 42 | 57 | **19** |
| Cognitive complexity, limit 20 | 22 | 29 | **6** |

These were small files that we wrote for the test, and each one started with a function already over the limit. Asking the agent for maintainable code in one sentence also helped, but left 13 of 36 results over the limit. [Read the study](research/feedback.md) or [check every number](research/feedback.json).

## Give it to your agent

[Install the `crapy` command](#run-it), then add the Skill to your project. This works with Claude Code, Codex, Cursor and [other agents](https://github.com/vercel-labs/skills).

```sh
npx skills add danibram/CRAPy
```

In Claude Code, you can install the [plugin](docs/agents.md#claude-code) instead of the standalone Skill.

```text
/plugin marketplace add danibram/CRAPy
/plugin install crapy@crapy
```

No Skills support? Paste [these instructions](examples/agents/AGENTS.md) into your `AGENTS.md` or `CLAUDE.md`. Either way, your agent runs one command before and after each edit.

```sh
crapy . --diff=HEAD --ratchet
```

- **It only answers for its own mess.** Old problems do not fail the check. Adding one or making one worse does.
- **It gets a place to start.** `gallery.ts:23 searchGallery  cognitive 22 -> 29 (limit 20)` names the function, the change and the limit.
- **It cannot pass by accident.** If CRAPy cannot read a file, it returns exit code 2 and says why.
- **It needs nothing else.** There is no server, account or API key, and your code stays on your machine.

## Run it

On macOS or Linux with glibc, install CRAPy from the [Homebrew tap](https://github.com/danibram/homebrew-tap).

```sh
brew install danibram/tap/crapy
```

The shell installer puts the latest release in `$HOME/.local/bin` after checking its SHA-256 checksum. On Windows, follow the [PowerShell instructions](docs/releases.md#windows-x64).

```sh
curl -fsSL https://raw.githubusercontent.com/danibram/CRAPy/main/install.sh | sh
export PATH="$HOME/.local/bin:$PATH"
crapy src
```

With Rust 1.94 and C/C++ compilers, `cargo install crapy --locked` works too.

CRAPy prints a summary and one line per problem. Here, [both branches of a condition](examples/review/shipping.ts) return the same price.

```text
examples/review/shipping.ts:2 shippingCost  identical_branches 1.00 (max 0)
```

| Command | What you get |
| --- | --- |
| `crapy src --functions` | Every function with its measurements |
| `crapy src --explain` | Why each function lost points |
| `crapy src --context` | Copied functions, JS/TS import cycles and modules nobody imports |
| `crapy src --coverage coverage/lcov.info` | Complex code that your tests barely touch |
| `crapy src --json` | A report for scripts |

Exit code 0 means continue, 1 means review and 2 means CRAPy could not verify the code.

## What fails the check

- Cognitive complexity above 20, which means control flow that is hard to follow
- More than 80 lines of code, when cognitive complexity is also above 5
- Control flow nested more than 4 levels deep
- A condition whose branches do the same thing

Everything else is a warning. You can [change any limit](docs/reference.md#configure-a-decision) in a TOML file, or copy [`examples/strict.toml`](examples/strict.toml) to keep the limits from CRAPy 0.2.

We tested these limits on public projects. AI reviewers would have changed [76 of 100](https://github.com/danibram/CRAPy/blob/main/research/recalibration.md) flagged functions in one sample of ten projects.

In a [second sample](research/release-confirmation.md) of ten more, it was 73 of 100. Only 2 of those were JavaScript, too few to confirm the limits there. CRAPy measures maintainability. It cannot tell you whether the code is correct, and no human maintainers have judged these results yet.

## Use in GitHub Actions

CRAPy can comment on each push with what got better and what got worse.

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
          ref: ${{ github.event.pull_request.head.sha }}
          persist-credentials: false
      - uses: danibram/CRAPy@action-v1.2.0
        with:
          path: src
          comment: per-commit
```

The Action checks the whole path, including code the pull request did not touch. Add `fail-on-review: false` to start without blocking anyone. [All options](docs/action.md)

### Live pull requests

These pull requests are open so you can read the whole exchange.

- [Free pickup that costs 5](https://github.com/danibram/CRAPy/pull/1). Two identical branches hide a pricing bug in TypeScript.
- [Same function, a quarter of the risk](https://github.com/danibram/CRAPy/pull/2). New tests bring a JavaScript CRAP score from 12 to 3.
- [Two files that import each other](https://github.com/danibram/CRAPy/pull/6). CRAPy finds the cycle and the fix removes it.

CRAPy 0.2.1 wrote these reports, before [the default limits changed](docs/migration.md#keep-the-earlier-crapy-limits).

[See all demo pull requests](https://github.com/danibram/CRAPy/pulls?q=is%3Apr+label%3Ademo)

<details>
<summary>Pin the installer and version in other CI systems</summary>

Run the `curl` command on its own and review `install-crapy.sh` before adding this block to CI. The URL pins the installer to a specific commit. The `sh` command selects CRAPy `v1.0.0` and requires the release archives to be available.

```sh
set -e
curl -fsSLo install-crapy.sh https://raw.githubusercontent.com/danibram/CRAPy/5818ea362b41241b1622015cfe1a905a45567560/install.sh
sh install-crapy.sh v1.0.0
export PATH="$HOME/.local/bin:$PATH"
crapy --version
```

</details>

## Languages

JavaScript, TypeScript, Go, Python and Rust have [their own validation studies](research/quality-audit.md). CRAPy also reads Bash, C, C#, C++, Elixir, Groovy, Java, Kotlin, Lua, Objective-C, Perl, PHP, Ruby and Tcl, with [some limitations](docs/reference.md#metrics-and-scope).

## More

[Everything it does](docs/features.md) · [CLI reference](docs/reference.md) · [Guide for agents](docs/agents.md) · [Rust library](docs/reference.md#call-crapy-from-rust) · [Studies, including the ones that failed](research/README.md) · [MIT license](LICENSE)

CRAPy replaces [crap4ts](https://github.com/danibram/crap4ts). [Migration guide](docs/migration.md)

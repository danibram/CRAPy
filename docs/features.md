# Everything CRAPy does

[Back to CRAPy](../README.md) · [CLI reference](reference.md)

## Check each function

- Measures cognitive and cyclomatic complexity, lines of code, nesting, parameters and boolean operators.
- Finds conditions whose branches do the same thing.
- Separates [blocking limits from warnings](reference.md#configure-a-decision). Warnings never change the exit code.
- Gives each function a [structural health score](scoring.md) from 0 to 100. `--explain` shows where it lost points.
- Reads your limits from a TOML file. [`strict.toml`](../examples/strict.toml) has the limits from CRAPy 0.2.

## Check only what changed

- Compares your working tree with any commit through [`--diff`](reference.md#compare-with-a-base-revision).
- Fails only on new or worse violations with `--ratchet`.
- Follows functions when you rename a file or move lines.
- Says so when it cannot tell which old function a new one came from.
- Shows how often each changed file changed in the last 100 commits.
- Supports a separate policy for each folder in a [monorepo](reference.md#monorepos).

## Use your test coverage

- Combines complexity and coverage in the CRAP score.
- Reads [LCOV, Istanbul JSON, Go coverprofiles and coverage.py JSON](reference.md#add-coverage).
- Compares coverage before and after a change with `--base-coverage`.

## Look across files

- Finds [functions copied exactly](reference.md#request-cross-file-context) within a language.
- Finds JavaScript and TypeScript import cycles.
- Lists JavaScript and TypeScript [modules that nothing seems to import](reference.md#possible-orphan-modules).

These reports never change the verdict.

## Work with agents

- Ships a [Skill](../examples/agents/SKILL.md) and templates for [`AGENTS.md`](../examples/agents/AGENTS.md) and [`CLAUDE.md`](../examples/agents/CLAUDE.md).
- Returns 0 to continue, 1 to review and 2 when it could not verify the code.
- Prints JSON with `--json`. Field names and meanings [stay the same throughout 1.x](reference.md#what-stays-stable).

## Run anywhere

- Reads 19 languages without building your project or running its code.
- Runs from the command line, as `cargo crapy`, as a [GitHub Action](action.md) or as a [Rust library](reference.md#call-crapy-from-rust).
- Comments on pull requests and shows what changed since the last push.
- Has [builds](releases.md) for macOS, Linux and Windows.

## Experimental

These are off by default or never affect the verdict.

- Suggestions of which lines to extract. Set `hints = true` in `policy.toml` and run `crapy src --config policy.toml`. We do not recommend them yet, because they [lost 9 of 12 tasks](../research/feedback.md) against plain findings.
- [Path counts, variable lifetimes and other measurements](experimental.md) under `--explain`.
- A [five-part score](scoring-v3.md) with `--health-model v3`.
- An [MCP server](agents.md#mcp-server) that you build from source.

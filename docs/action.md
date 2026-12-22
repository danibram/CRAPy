# Run CRAPy in GitHub Actions

Start with the [complete workflow](../README.md#use-in-github-actions). The action runs on GitHub-hosted Ubuntu and macOS runners. It installs the release that matches the action's version in the runner's temporary directory. The runner needs no Rust installation. The action verifies the download against the release checksum and writes GitHub Checks annotations and a job summary.

## Pull request comments

The README uses `danibram/CRAPy@action-v1.1.0`, which runs CLI 0.2.1. The earlier `v0.2.1` tag supports checks only. For comments, give the job `contents: read` and `pull-requests: write`. GitHub provides the token.

- Set `comment: per-commit` to keep a report for each push, as in [the JavaScript demo](https://github.com/danibram/CRAPy/pull/2). Repeating the check on the same commit updates that report.
- Set `comment: true` to update one report per source path as the PR changes.
- Omit `comment` and the write permission to keep results in Checks.

Comments run on same-repository `pull_request` events. Forks and Dependabot get checks only. The comment links to the commit and shows up to ten findings, warnings, errors or cycles and the first ten functions. Use the JSON output for the full list.

With `context: true`, the unreleased action lists up to eight module paths per import cycle in alphabetical order. For larger cycles, it also shows the total number of modules. To see which modules import each other, check `modules.javascript_and_typescript` in the JSON report.

With `comment: true`, add this block alongside `runs-on` in the job that posts the comment.

```yaml
concurrency:
  group: crapy-latest-${{ github.event.pull_request.number }}-${{ matrix.path || 'src' }}
  cancel-in-progress: true
```

Use one group per PR and source path, even across workflows. Replace `src` with the action's `path` input. If you scan several paths in a matrix, use `${{ matrix.path }}` for the action's `path` too. This lets each path run independently.

When a new push starts a check in the same group, GitHub cancels the older job to prevent competing updates. The script checks the PR head before writing, but an update already in flight can still overwrite a newer result.

## What changed since the previous check

The second report links to the previous commit and shows changes in either direction. For example, [adding discount tests](https://github.com/danibram/CRAPy/pull/2#issuecomment-7838296875) brought CRAP from 12 to 3. [Grouping the address fields](https://github.com/danibram/CRAPy/pull/4#issuecomment-7838296341) reduced the parameter count from 6 to 4.

The published `action-v1.1.0` compares CRAP, line coverage, cyclomatic complexity, parameter count and identical branches. It also compares warning counts and, when both scans include context, import cycle counts. Missing measurements appear as `n/a`. The current policy determines the verdict independently of these changes.

The unreleased action shows cognitive complexity in the function table and tracks changes in cognitive complexity, nesting and code lines. On open PRs, the first run after upgrading from `action-v1.1.0` sets a new baseline. The bot compares the next commit against that baseline.

The bot now compares warning counts only when both reports include them. An empty warning list counts as zero. A configuration error that prevents the scan leaves the count unknown.

For a new commit, the bot reads the last report it posted on the same PR for the same source path and comment mode. A hidden section of the comment stores measurements and hashed file and function identifiers for up to 100 functions, prioritizing those that need review or lack data.

On a rerun, the bot uses only the baseline it saved in that commit's comment. If the comment has no baseline or the bot can't read it, the bot updates the report without a comparison. With `comment: per-commit`, editing an earlier report can't change a later commit's baseline. The comparison never affects the verdict or exit code.

The comment comparison is separate from the CLI change review. `action-v1.1.0` does not run `--diff` or `--ratchet`. For a check that does not depend on comment history, add a CLI step as described in [the migration guide](migration.md#check-the-same-change-locally-and-in-ci). The first run after upgrading from `action-v1.0.0` establishes a baseline.

CRAPy matches functions by file and name. Moving a function within its file preserves the comparison. Renames, moves between files and ambiguous names skip it. The comment shows up to ten changed rows. Use the JSON report for a complete scan of the current revision.

## Inputs

| Input | Default | Use |
| --- | --- | --- |
| `path` | `.` | File or directory to check, relative to the workspace |
| `comment` | `false` | Use `true` for one comment per path or `per-commit` for a history. |
| `context` | `false` | Include duplicate functions and JS/TS import cycles in the JSON report. Comments also show cycles. |
| `config` | Built-in limits | Path to a [TOML policy](reference.md#configure-a-decision) |
| `coverage` | None | One report path per line. Each file should appear in only one report. |
| `fail-on-review` | `true` | Set to `false` to present findings as warnings. Exit 2 still fails the job. |

Generate coverage before this step. Omit any inputs you don't need.

```yaml
- uses: danibram/CRAPy@action-v1.1.0
  id: quality
  with:
    path: src
    config: crapy.toml
    coverage: coverage/lcov.info
    fail-on-review: false
- name: Inspect the report
  if: always() && steps.quality.outputs.report != ''
  env:
    REPORT: ${{ steps.quality.outputs.report }}
    VERDICT: ${{ steps.quality.outputs.verdict }}
  run: |
    echo "$VERDICT"
    jq '.findings' "$REPORT"
```

The `verdict` output preserves the CLI result even in advisory mode. The `report` output gives the absolute path to the complete JSON file for the rest of the job. It can contain source paths and identifiers. Choose what to retain before uploading it as an artifact.

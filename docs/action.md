# Run CRAPy in GitHub Actions

Start with the [complete workflow](../README.md#use-in-github-actions). The action runs on GitHub-hosted Ubuntu and macOS runners. It installs the release that matches the action's version in the runner's temporary directory. The runner needs no Rust installation. The action verifies the download against the release checksum and writes GitHub Checks annotations and a job summary.

## Pull request comments

The README uses `danibram/CRAPy@action-v1.0.0`, which runs CLI 0.2.1. The earlier `v0.2.1` tag supports checks only. For comments, give the job `contents: read` and `pull-requests: write`. GitHub provides the token.

- Set `comment: per-commit` to keep a report for each push, as in [the JavaScript demo](https://github.com/danibram/CRAPy/pull/2). Repeating the check on the same commit updates that report.
- Set `comment: true` to update one report per source path as the PR changes.
- Omit `comment` and the write permission to keep results in Checks.

Comments run on same-repository `pull_request` events. Forks and Dependabot get checks only. The comment links to the commit and shows up to ten findings, warnings, errors or cycles and the first ten functions. Use the JSON output for the full list.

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
- uses: danibram/CRAPy@action-v1.0.0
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

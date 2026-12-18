# Run CRAPy in GitHub Actions

Start with the [complete workflow](../README.md#use-in-github-actions). The action runs on GitHub-hosted Ubuntu and macOS runners. It installs the release that matches the action's version in the runner's temporary directory. It needs read access to the checkout. It sends annotations to GitHub Checks and writes a job summary without posting comments.

## Inputs

| Input | Default | Use |
| --- | --- | --- |
| `path` | `.` | File or directory to check, relative to the workspace |
| `config` | Built-in limits | Path to a [TOML policy](reference.md#configure-a-decision) |
| `coverage` | None | One report path per line. Each file should appear in only one report. |
| `fail-on-review` | `true` | Set to `false` to present findings as warnings. Exit 2 still fails the job. |

Generate coverage before this step. Omit any inputs you don't need.

```yaml
- uses: danibram/CRAPy@v0.2.1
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

# Moving from crap4ts to CRAPy

[CRAPy](../README.md) supersedes [crap4ts 0.6](https://github.com/danibram/crap4ts/tree/41e37bb). The main change is what can fail a build. A `crap4ts --baseline … --fail-regression` job compares revisions. CRAPy evaluates the selected source as it exists now. An unchanged legacy function can trigger review on the first run.

Keep the old job in place during the comparison if your team depends on detecting regressions. Start CRAPy on one package, inspect the results and choose limits before making the job required.

## Try both commands on the same checkout

[Install the Rust CLI](../README.md#run-it). Keep your existing test command and generate coverage from the same revision. For example, with an Istanbul report and a CRAP cap of 50, the old command was

```sh
crap4ts src --coverage coverage/coverage-final.json --fail-on 50
```

In your project, create `crapy.toml` with this top-level entry.

```toml
max_crap = 50
```

Then run

```sh
crapy src --config crapy.toml --coverage coverage/coverage-final.json --functions
```

The seven structural rules still apply. The CRAP cap requires coverage for every measured function. To inspect structure before you have coverage, omit both the cap and the coverage argument. CRAPy uses standard cyclomatic complexity in the formula. Its parser and coverage mapping can change the values you saw in crap4ts.

## Translate your setup

| In crap4ts | In CRAPy |
| --- | --- |
| `bunx @danibram/crap4ts` or `npx` | Install a [release binary](releases.md) or build with Cargo. Node and Bun are unnecessary for analysis. |
| `crap.config.json` or the `crap` field in `package.json` | Pass a TOML file with `--config`. No automatic conversion or config discovery. |
| `--threshold` | Inspect CRAP in the JSON report. The optional [warning limits](reference.md#try-a-limit-without-changing-the-verdict) apply to structural metrics. |
| `--fail-on 50` | Set `max_crap = 50` in TOML. Check the other limits too. |
| `--complexity cognitive` | Both complexity measures appear in the report. Set the `cognitive` limit separately. |
| Coverage for multiple packages | Repeat `--coverage` for disjoint source files. Merge overlapping coverage upstream. |
| Workspaces and path overrides | Run once per source root with its own policy. Revisit inline suppressions and generated paths. |
| Baselines, move detection, Git churn and `--fail-regression` | Use `--diff` and `--ratchet` for the comparison and the churn hotspots. See [Check the same change locally and in CI](#check-the-same-change-locally-and-in-ci). |
| SARIF, PR comments and generated workflows | CRAPy emits text or JSON. Any integration that publishes results needs its own adapter. |

## Run in CI

Use the [GitHub Action](action.md) to annotate findings or install CRAPy in the runner with `cargo install crapy --locked`. For reproducible builds, pin the checkout to a reviewed commit and keep `Cargo.lock`. In your application checkout, this POSIX shell step saves the report and propagates the decision even when the runner enables `set -e`.

```sh
status=0
crapy src --json > crapy-report.json || status=$?
case "$status" in
  0) echo "CRAPy passed" ;;
  1) echo "Review findings in crapy-report.json" ;;
  2) echo "Check errors in crapy-report.json" >&2 ;;
  *) echo "CRAPy could not run" >&2 ;;
esac
exit "$status"
```

For an advisory rollout, handle exit 1 as a successful job after saving the findings. Keep exit 2 visible. Treating every nonzero exit as a warning hides missing reports and parse failures.

## Check the same change locally and in CI

`action-v1.1.0` is unchanged and does not run these options. Add a separate CLI step. Check out the PR head, fetch enough history and pass the merge-base commit explicitly. CRAPy never guesses `origin/main`, fetches or reads the last comment.

```sh
base=$(git merge-base origin/main HEAD)
status=0
crapy src --diff="$base" --ratchet --json > crapy-change.json || status=$?
exit "$status"
```

Locally, run `crapy src --diff=HEAD --ratchet --json` before you commit. The same two trees give the same verdict, exit code and changes in both places. Exit 0 is `continue`, 1 is `review` and 2 is `unverified`, including an unresolved base. Only the churn hotspots depend on history depth. A fork, a rerun or a truncated PR comment cannot change the result because the comment is never an input.

Before retiring your old check, compare file lists, coverage and a few individual functions. Look at [the JSON fields](reference.md#read-the-report) and confirm that the new job covers the source paths you intend to enforce.

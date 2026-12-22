# Migrating to CRAPy

## Keep the earlier CRAPy limits

To keep all seven earlier limits, copy [`examples/strict.toml`](../examples/strict.toml) into your project at the same path and run this command.

```sh
crapy src --config examples/strict.toml
```

In Rust, pass `Policy::strict()` in place of `Policy::default()`. Both options restore the cognitive limit of 15 and the 60-line limit at any complexity. They also enforce the original maxima of 10 for cyclomatic complexity, 5 parameters and 3 boolean operators per expression.

The new defaults focus on maintainability. In the [second recalibration round](../research/recalibration.md) across ten new projects, AI models did all the reviews and recommended changes to 76 of 100 functions flagged by these limits.

| Metric | What blocks by default now | What only warns |
| --- | --- | --- |
| `cognitive` | Above 20 | 16 through 20 |
| `code_lines` | Above 80 with cognitive complexity above 5 | Above 80 with cognitive complexity of 5 or less |
| `nesting` | Above 4 | None |
| `identical_branches` | Above 0 | None |
| `cyclomatic` | Never | Above 10 |
| `parameters` | Never | Above 5 |
| `max_boolean_operators` | Never | Above 3 per expression |

In the [Python demo](https://github.com/danibram/CRAPy/pull/4#issuecomment-7838256289), CRAPy 0.2.1 blocked the sixth parameter of `invoice`, while the 1.0 defaults only warn and [`examples/strict.toml`](../examples/strict.toml) keeps the five-parameter limit.

Partial TOML files inherit the new defaults for omitted keys. Keep any top-level limits you already enforce. For example, `parameters = 5` still blocks a sixth parameter. If you set `code_lines = 60`, add `code_lines_min_cognitive = 0` to enforce it on every function. A `[warn]` table replaces the [built-in warning list](reference.md#try-a-limit-without-changing-the-verdict).

In Rust `Policy` literals, `cyclomatic`, `parameters` and `max_boolean_operators` now take `Option<usize>`. Use `Some(limit)` to enforce a limit. The `warn` field takes `Some(map)` for custom warnings or `None` for built-in warnings. Use `..Policy::strict()` to inherit the previous limits, including `code_lines_min_cognitive = 0`.

## Update Rust matches

Include a wildcard arm `_` in each `match` on `HealthModel`, `ComparisonError`, `ChangeStatus` or `FunctionMatch` to handle variants that minor releases may add.

When destructuring a result such as `FunctionLocation`, include `..` to ignore future fields. For example, use `let FunctionLocation { path, function, .. } = change.location;`.

## Moving from crap4ts to CRAPy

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

The [default structural limits](reference.md#configure-a-decision) still apply. The CRAP cap requires coverage for every measured function. To inspect structure before you have coverage, omit both the cap and the coverage argument. CRAPy uses standard cyclomatic complexity in the formula. Its parser and coverage mapping can change the values you saw in crap4ts.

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

`action-v1.1.0` is unchanged and does not run these options. Add a separate CLI step. Check out the PR head and fetch enough history to find the merge base. CRAPy never guesses `origin/main`, fetches or reads the last comment.

If Git cannot find a merge base, the script passes `missing merge base` to CRAPy. Git forbids spaces in ref names, so CRAPy reports `unverified` even when a shallow clone contains both branch tips.

```sh
base=$(git merge-base origin/main HEAD) || base='missing merge base'
status=0
crapy src --diff="$base" --ratchet --json > crapy-change.json || status=$?
exit "$status"
```

Locally, run `crapy src --diff=HEAD --ratchet --json` before you commit. The same two trees give the same verdict, exit code and changes in both places. Exit 0 is `continue`, 1 is `review` and 2 is `unverified`, including an unresolved base. Only the churn hotspots depend on history depth. A fork, a rerun or a truncated PR comment cannot change the result because the comment is never an input.

Before retiring your old check, compare file lists, coverage and a few individual functions. Look at [the JSON fields](reference.md#read-the-report) and confirm that the new job covers the source paths you intend to enforce.

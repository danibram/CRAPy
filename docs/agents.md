# CRAPy for agents

## CLI with the Skill

CRAPy supports agent checks through the CLI with the [`crapy` Skill](../examples/agents/SKILL.md).
If your agent cannot load the Skill, copy the [AGENTS.md](../examples/agents/AGENTS.md)
or [CLAUDE.md](../examples/agents/CLAUDE.md) template into your project's agent instructions.
All three use the same check without an MCP server, hooks or configuration changes.

> Check the edited path against the base before and after your edit. Explain the first new violation at its evidence line. Fix the behavior, run the relevant tests and compare again. If the check is unverified, report the missing evidence. Do not relax the policy to pass.

With `crapy` on your `PATH`, run this in the folder you want to check before and after editing.
If `HEAD` might change, use the same `--diff=<sha>` both times.

```sh
crapy . --diff=HEAD --ratchet
```

`--diff=HEAD` compares that folder with its contents in the current commit. `--ratchet` makes the
exit code follow the [comparison](reference.md#compare-with-a-base-revision).
Unchanged violations can leave the full scan at `review` while the comparison returns 0.
Exit 1 means a violation appeared or grew.
For example, if the comparison reports `identical_branches` at `cost.ts:2`, run
`crapy cost.ts --explain` and explain why both branches produce the same result.
Exit 2 means CRAPy could not verify the edit. Report what prevented the comparison
even if CRAPy also found violations.

## Check optional syntax rules

All rules default to `"off"`. Under `[rules]` in `crapy.toml`, add a line
for each check you want. The [example policy](../examples/policy.toml) has
these lines commented out.

| Setting under `[rules]` | Warns | No warning | Languages |
| --- | --- | --- | --- |
| `swallowed_error = "warn"` | `save().catch(() => {})` | `save().catch(log)` | JavaScript, MozJS, TypeScript, TSX, Python, Go, Rust |
| `stub = "warn"` | `function pay() { /* TODO */ }` | `function pay() { /* TODO: retry */ return charge() }` | JavaScript, MozJS, TypeScript, TSX, Python, Go, Rust |
| `unsafe_cast = "warn"` | `x as any` | `x as unknown` | TypeScript, TSX |
| `redundant_wrapper = "warn"` | `const total = x => sum(x); export const bill = total(items);` | `export const total = x => sum(x); export const bill = total(items);` | JavaScript, MozJS, TypeScript, TSX, Python |

Run `crapy . --diff=HEAD --ratchet --config crapy.toml --json` before and after
the edit. Read `comparison.diagnostics` for added or changed lines and
`candidate.rules_unavailable` for languages a rule skipped. Check the source
at each reported line before acting on the suggested fix. These
[rules](reference.md#optional-syntax-rules) only warn. They leave scores,
verdicts and exit codes unchanged. We haven't measured their precision on
real projects yet. CR-034 tracks that work.

## Act on an extraction hint

For a new or worsened violation, read the hint below the finding or in
[`comparison.hints`](reference.md#extraction-hints) with `--json`. Use `hotspots`
to locate complex code and `extract` for the proposed block. If `extract` is
`null`, review the control flow without forcing a split.

Follow the hint only if you can give the block a meaningful name.
In [`draw`](../README.md#read-an-extraction-hint), `take_one_per_project` describes
the whole loop. Check the inputs and outputs against the source. CRAPy infers
them by name and scope, so check for mutations through aliases even when
`outputs` is empty. If `returns` is true, preserve the early exit in the caller.

Run the relevant tests and repeat the comparison after each edit. If `enough`
is false, check which limit the caller still exceeds. Stop splitting once
both functions meet the limits. A lower number alone is no reason to split again.

## Why the Skill is the default

Sonnet solved 15 of 15 tasks with the Skill in both [E1](../research/e1.md) and
[E1b](../research/e1b.md). The hook tied the Skill both times. MCP tied in E1
and used 54% more tokens than the Skill in E1b. MCP scored 14 of 15 in E1b
because the scorer counted inlining a helper as a failure even though the tests
passed. Both studies were inconclusive. Neither included a control group without
CRAPy, so we cannot tell whether CRAPy helped Sonnet solve more tasks.

The CRAPy package excludes the experimental hook in `benchmark/`.

## MCP server

The MCP server is **not part of the release**. With MCP, Sonnet solved no more
tasks than with the Skill and never saved the 40% in time or tokens that
[E1 required](plans/validation.md#e1-choose-an-agent-entry-point).
The `mcp` Cargo feature is off by default. To try the prototype
on a larger repository or with another model, build it from the CRAPy source root.

```sh
cargo build --locked --features mcp
```

Run the resulting `target/debug/crapy` binary with the `mcp` argument from the
root of the project you want to check.

`crapy mcp` is a read-only [MCP](https://modelcontextprotocol.io) server over stdio. It reads files
on every request, so edits show up on the next call. Comparisons use Git and temporary
snapshots outside the working tree. The server leaves the checkout unchanged.

The **root** is the folder where `crapy mcp` starts. All input paths must be relative to it. A path that
leaves the root (also through a symbolic link) or does not exist is a tool error (`isError: true`),
not a protocol error. An unknown tool is JSON-RPC error `-32602`.

Each `tools/call` result has `content` (one text item with the JSON) and `structuredContent` (the
same object). All three tools use the default health model and accept an optional
`config` string. Pass the TOML file path relative to the server root, even when
`path` names a subdirectory. Omit `config` to use the default policy.

For example, call `analyze_path` with these arguments to use the rules in `crapy.toml`.

```json
{"path": "src", "config": "crapy.toml"}
```

### `analyze_path`

Analyzes a file or a folder.

| Argument | Type | Notes |
| --- | --- | --- |
| `path` | string | File or folder, relative to the root. |
| `config` | string, optional | TOML policy path relative to the server root. |
| `limit` | integer ≥ 1, optional | Findings per page. Default 50. |
| `cursor` | string, optional | The `next_cursor` of the previous page. |

Result:

- `verdict`: `continue`, `review` or `unverified`, as in the CLI.
- `counts`: `files`, `functions` and `flagged` (functions with a finding).
- `errors`: files that could not be read or parsed. A partial scan is a valid result with
  verdict `unverified`.
- `findings`: one page of `file`, `function`, `line`, `rule` (the CLI's `metric`), `value`, `bound`
  and `limit`.
- `next_cursor`: `null` on the last page.

`verdict`, `counts` and `errors` describe the whole scan on every page. With a rule
enabled, each page also includes the full `diagnostics` and `rules_unavailable`
lists. The cursor moves only through `findings`.

### `explain_function`

Explains the innermost function that contains a line of a source file.

| Argument | Type | Notes |
| --- | --- | --- |
| `path` | string | Source file, relative to the root. |
| `line` | integer ≥ 1 | 1-based line. |
| `config` | string, optional | TOML policy path relative to the server root. |

Result:

- `function`: `name`, `line` and `end`.
- `model`: the health model.
- `verdict` and `health`: the function's verdict and structural health.
- `points_lost`: the `metric` and `points` that lower the health.
- `violations`: `rule` and `line` for each limit the function exceeds.
- `hint` contains the [extraction hint](reference.md#extraction-hints) or `null` if
  the function is ambiguous or has no hint.
- `alternatives`: other functions (`name`, `line`, `end`) that tie with the chosen one, for example
  two arrow functions declared on the same line.
- `ambiguous`: `true` when two or more functions share the chosen one's name, first line and last
  line (they also appear in `alternatives`); `false` otherwise. When `true`, `violations` is empty:
  no finding is attributed to any of them.

With a rule enabled, `rules_unavailable` covers the file and `diagnostics`
includes only matches in the selected function. Nested functions get their
own matches. An ambiguous selection returns an empty `diagnostics` list.
A line outside every function is a tool error.

### `compare_changes`

Compares a folder in the working tree with a Git revision. The result is the full JSON document from
`crapy <path> --diff=<base> --json` with the same policy and coverage reports.

| Argument | Type | Notes |
| --- | --- | --- |
| `path` | string | Folder in a Git working tree, relative to the server root. Use `.` for the server root. |
| `base` | string, optional | Git revision. Defaults to `HEAD`. |
| `coverage` | array of strings, optional | Working tree report paths, one per `--coverage`. |
| `base_coverage` | array of strings, optional | Separate base report paths, one per `--base-coverage`. |
| `config` | string, optional | TOML policy path relative to the server root. Both revisions use the same policy. |

Read `comparison.verdict` to decide whether the edit made a limit worse. Unchanged debt
can leave `comparison.candidate_verdict` at `review` while the comparison returns `continue`.
Check `comparison.base_verdict` for the previous scan and `comparison.changes` for each
metric's `before`, `after` and `worsened` values. Use `comparison.hints` for the
edit. The full scan in `candidate.hints` can include unchanged functions.
The same distinction applies to [rule diagnostics](#check-optional-syntax-rules).
`comparison.diagnostics` covers added or changed lines and `candidate.diagnostics`
covers the full scan.

An unresolved match appears in `errors`. A missing Git revision or a folder
outside a Git working tree also yields `unverified`. In those cases the document
can contain only `mode`, `verdict` and `errors`. The tool returns the document with
`isError: false`.

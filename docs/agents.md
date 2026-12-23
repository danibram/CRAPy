# CRAPy for agents

## CLI with the Skill

CRAPy supports agent checks through the CLI with the [`crapy` Skill](../skills/crapy/SKILL.md).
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

## Claude Code

[Install the CLI](../README.md#run-it) first. Choose either the plugin or the standalone Skill.
To install the plugin in Claude Code, run these commands in order.

```text
/plugin marketplace add danibram/CRAPy
/plugin install crapy@crapy
```

Run `/reload-plugins`, then ask `/crapy:crapy Check my changes against HEAD`.

## Codex and Cursor

With the CLI on your path, run one of these commands in your project.

| Agent | Install | Try it |
| --- | --- | --- |
| Codex | `npx skills add danibram/CRAPy --skill crapy -a codex` | `$crapy Review my changes against HEAD` |
| Cursor | `npx skills add danibram/CRAPy --skill crapy -a cursor` | Ask Cursor to check your changes with CRAPy. |

The [Cursor plugin](../.cursor-plugin/plugin.json) also includes an optional
[review rule](../rules/crapy.mdc). To use the rule with the standalone Skill,
copy it to `.cursor/rules/crapy.mdc` in your project.

## Optional extraction hints

CRAPy skips experimental [extraction hints](reference.md#extraction-hints) by default.
If the project's policy sets `hints = true`, pass the file with `--config`.
When a finding includes a hint, check the proposed block against the source.
Look for mutations through aliases and preserve early returns.
Run the relevant tests and repeat the comparison after each edit.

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

For example, call `analyze_path` with these arguments to apply the limits in `crapy.toml`.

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

`verdict`, `counts` and `errors` describe the whole scan on every page. The cursor moves only through `findings`.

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
- `hint` appears only when the policy sets `hints = true`. It contains the
  [extraction hint](reference.md#extraction-hints) or `null` if the function is ambiguous or has no hint.
- `alternatives`: other functions (`name`, `line`, `end`) that tie with the chosen one, for example
  two arrow functions declared on the same line.
- `ambiguous`: `true` when two or more functions share the chosen one's name, first line and last
  line (they also appear in `alternatives`); `false` otherwise. When `true`, `violations` is empty:
  no finding is attributed to any of them.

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
metric's `before`, `after` and `worsened` values. Only policies with `hints = true` include
`comparison.hints` for new or worsened violations and `candidate.hints` for the full scan.

`comparison.unmatched` lists functions whose uncertain match does not affect the verdict.
If CRAPy can show that a violation got worse against every possible base match,
it records the regression in `comparison.changes` with status `"unmatched"` and
`worsened: true`. That regression can trigger `review`.

If CRAPy needs the match to decide whether a violation got worse, it lists the
candidate in both `errors` and `comparison.errors`. The verdict is `unverified`
even if CRAPy confirmed a regression elsewhere.

A missing Git revision or a folder outside a Git working tree also yields
`unverified`. In those cases the document can contain only `mode`, `verdict` and
`errors`. The tool returns the document with `isError: false`.

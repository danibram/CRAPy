# CRAPy for agents

## CLI check without MCP

Copy [AGENTS.md](../examples/agents/AGENTS.md) or [CLAUDE.md](../examples/agents/CLAUDE.md)
into your project's agent instructions, or use [SKILL.md](../examples/agents/SKILL.md)
as the `crapy` skill. All three use the same instruction.

> Check the edited path against the base before and after your edit. Explain the first new violation at its evidence line. Fix the behavior, run the relevant tests and compare again. If the check is unverified, report the missing evidence. Do not relax the policy to pass.

With `crapy` on your `PATH`, run the recipe from the Git root before and after editing.
It needs no MCP server, hooks or configuration changes. If the agent has no `TMPDIR`,
the recipe supplies `/tmp` for this command so Git can find a temporary directory on macOS.

`--diff=HEAD` compares the working tree with the current commit. `--ratchet` makes the
exit code follow the [comparison](reference.md#compare-with-a-base-revision).
Unchanged violations can leave the full scan at `review` while the comparison returns 0.
Exit 1 means a violation appeared or grew.
For example, if the comparison reports `identical_branches` at `cost.ts:2`, run
`crapy cost.ts --explain` and explain why both branches produce the same result.
Exit 2 means CRAPy could not verify the edit. Report what prevented the comparison
even if CRAPy also found violations.

## MCP server

`crapy mcp` is a read-only [MCP](https://modelcontextprotocol.io) server over stdio. It reads files
on every request, so edits show up on the next call. Comparisons use Git and temporary
snapshots outside the working tree. The server leaves the checkout unchanged.

The **root** is the folder where `crapy mcp` starts. All input paths must be relative to it. A path that
leaves the root (also through a symbolic link) or does not exist is a tool error (`isError: true`),
not a protocol error. An unknown tool is JSON-RPC error `-32602`.

Each `tools/call` result has `content` (one text item with the JSON) and `structuredContent` (the
same object). `analyze_path` and `explain_function` give the evidence of `crapy <path> --json --explain` with the default
policy and health model.

### `analyze_path`

Analyzes a file or a folder.

| Argument | Type | Notes |
| --- | --- | --- |
| `path` | string | File or folder, relative to the root. |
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

`verdict`, `counts` and `errors` describe the whole scan on every page; the cursor only moves the
window over `findings`.

### `explain_function`

Explains the innermost function that contains a line of a source file.

| Argument | Type | Notes |
| --- | --- | --- |
| `path` | string | Source file, relative to the root. |
| `line` | integer ≥ 1 | 1-based line. |

Result:

- `function`: `name`, `line` and `end`.
- `model`: the health model.
- `verdict` and `health`: the function's verdict and structural health.
- `points_lost`: the `metric` and `points` that lower the health.
- `violations`: `rule` and `line` for each limit the function exceeds.
- `alternatives`: other functions (`name`, `line`, `end`) that tie with the chosen one, for example
  two arrow functions declared on the same line.
- `ambiguous`: `true` when two or more functions share the chosen one's name, first line and last
  line (they also appear in `alternatives`); `false` otherwise. When `true`, `violations` is empty:
  no finding is attributed to any of them.

A line outside every function is a tool error.

### `compare_changes`

Compares the working tree with a Git revision. The result is the full JSON document from
`crapy <path> --diff=<base> --json` with the same policy and coverage reports.

| Argument | Type | Notes |
| --- | --- | --- |
| `path` | string | Git working tree root. Use `.` if the server started there. |
| `base` | string, optional | Git revision. Defaults to `HEAD`. |
| `coverage` | array of strings, optional | Working tree report paths, one per `--coverage`. |
| `base_coverage` | array of strings, optional | Separate base report paths, one per `--base-coverage`. |
| `config` | string, optional | TOML policy for both revisions, as with `--config`. |

Read `comparison.verdict` to decide whether the edit made a limit worse. Unchanged debt
can leave `comparison.candidate_verdict` at `review` while the comparison returns `continue`.
Check `comparison.base_verdict` for the previous scan and `comparison.changes` for each
metric's `before`, `after` and `worsened` values.

An unresolved match appears in `errors`. A missing Git revision or an existing folder
that is not a working tree root also yields `unverified`. In those cases the document
can contain only `mode`, `verdict` and `errors`. The tool returns the document with
`isError: false`.

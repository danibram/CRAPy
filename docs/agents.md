# crapy for agents: `crapy mcp`

`crapy mcp` is a read-only [MCP](https://modelcontextprotocol.io) server over stdio. It never runs
project commands and never writes files; it reads files on every request, so edits made during a
session show up on the next call.

The **root** is the folder where `crapy mcp` starts. Every `path` is relative to it. A path that
leaves the root (also through a symbolic link) or does not exist is a tool error (`isError: true`),
not a protocol error. An unknown tool is JSON-RPC error `-32602`.

Each `tools/call` result has `content` (one text item with the JSON) and `structuredContent` (the
same object). Both tools give the evidence of `crapy <path> --json --explain` with the default
policy and health model.

## `analyze_path`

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

## `explain_function`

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

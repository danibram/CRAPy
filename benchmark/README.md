# Refactoring benchmark

Can a score distinguish a simpler implementation from an edit that merely improves the number? [The results](results.md) compare v1, v2 and [both v3 modes](../docs/scoring-v3.md) on 16 hand-written Python pairs. [The JSON report](results.json) records the function lists, source hashes, policy, analyzer versions, verdicts and measurement changes.

## Reproduce the comparison

Run from the CRAPy root with Python 3.13 or later. The comparison uses only the standard library and the release CLI. The agent tests also need the debug CLI, Git, Cargo and Node with TypeScript support.

```sh
cargo build --locked
cargo build --release --locked
python3 -m unittest discover -s benchmark -v
python3 benchmark/run.py --check
```

To refresh both reports after a deliberate change, run `python3 benchmark/run.py` and inspect the differences. The check fails if a report changes. A disagreement with a design hypothesis is a recorded finding.

## How a pair enters the report

1. [The fixtures](fixtures.py) define a before function, an after function, an expected direction, a finite input domain and an oracle for each pair. The runner calls only these local fixtures. It accepts no code or directory arguments.
2. [The runner](run.py) checks both implementations against the oracle for every input before scoring any pair. It compares return values and their top-level types. Inputs are immutable. Exceptions stop the run. [A negative test](test_benchmark.py) substitutes an implementation that always accepts a booking and verifies that the analyzer never runs.
3. The runner takes each entry function and all transitively referenced helper functions from the same module. It writes each side to a separate temporary Python file. CRAPy reads each file independently with the default policy under each model. Missing functions, analyzer failures or a verdict change between models stop the comparison.
4. The runner rounds summaries to six decimals and compares the two sides. Each pair gets one vote, regardless of how many inputs it checks. A total of 1,982 input cases provides bounded behavior checks. Repeated inputs across transformations do not create independent evidence of quality.

## What the summaries measure

**Worst health** is the lowest structural score in the task, including its helpers. A higher minimum counts as improvement. **Task loss** sums `100 - structural_health` across those same functions. A lower total counts as improvement. Total loss can exceed 100. It favors fewer helpers and can penalize useful extraction. Neither summary changes a function's score or a runtime verdict.

Eight pairs hypothesize improvement through simpler guards, removal of duplication, less mutable state, flatter loops, named expressions or extraction of distinct responsibilities. Three hypothesize deterioration through forwarding layers, fragmentation or redundant branches. Five expect ties for renaming, comments, relocation, wrapping and packing statements. These expectations express design judgments. They have no independent human ratings.

The JSON sums counts for nesting area, simple statements, duplicated statements, boolean operators, tracked variables, reads, reassignments and local dependency edges. It reports the largest function value for each other experimental metric. A missing measurement on any function makes that task aggregate unavailable. A maximum NPath describes one function and cannot represent a path count across calls.

## What to inspect

- `name_expression` cuts the longest expression from eight operators to two. V2 penalizes the extra body line. V3 gains 0.22 points after accounting for the new statement and dependencies.
- `wrap_expression` keeps ten tokens while changing one body line into four. V2 lowers the score. `pack_statements` gains points by putting three statements on one line. V3 ties on both controls.
- `fragment_gap` improves the lowest score by spreading a subtraction and a sign check across three functions. Total loss rises. `extract_responsibilities` also raises total loss even though the extracted functions handle different business rules.
- `flatten_loop` reduces nesting area and adds operators. Two measurements point in different directions. An independent reviewer could reasonably prefer either implementation.

Use the pairs to diagnose regressions. Validate future weights on other tasks and independent reviewers before interpreting a higher match count as a better model.

## Fragmentation study

[Ten separate tasks](fragmentation.py) each start with one function. A trivial split moves code but leaves the reader tracing the same decision across functions. A genuine extraction gives a rule its own inputs and result. For example, the checkout split passes a partial freight charge and all four inputs to `finish`. The extraction gives `standard_freight` everything it needs to quote delivery before an express upgrade.

Each task stores its base once. The module builds both variants from that source and keeps all three available to `run.task` through Python's source cache. The fixtures use plain functions with positional arguments. The [tests](test_fragmentation.py) compare return types and values against an independent oracle over each declared domain. These checks cover behavior on those inputs. They cannot establish whether a split helps a maintainer.

Review the functions before reading `why_trivial` and `why_genuine`. Identify a rule you could change and test in isolation. Keep the caller's contract in view. The CSV reader requires `import_row(row, number)` to return `(number, status)`, so the adapter keeps the line number out of order validation. Flag a case for revision if either label is debatable.

Run the checks and print a task from the CRAPy root.

```sh
cargo build --locked --release -q
python3 -m unittest discover -s benchmark -p test_fragmentation.py
cd benchmark
python3 - <<'PY'
from fragmentation import TRIPLES
from run import task

case = next(t for t in TRIPLES if t.name == "checkout")
for entry in (case.base, case.trivial, case.genuine):
    print("\n\n".join(task(entry).values()))
PY
```

The [E2 study](../research/fragmentation.md) compares the frozen candidate with v2 task loss and worst health. From the CRAPy root, run `python3 benchmark/fragmentation_score.py` to regenerate the [measurements](../research/fragmentation.json) with the release CLI. Run `python3 -m unittest discover -s benchmark -p 'test_fragmentation*.py'` to check the oracles and replay the recorded decision without rewriting the file.

## Agent studies

E1 and E1b use [the original limits](../examples/strict.toml) for task checks, the edit hook, the CLI skill and scoring. The tasks depend on specific findings. For example, [the rentals task](agent-tasks/py-02-rentals/task.json) asks the agent to fix a `parameters` finding in `_stay_total`. With the current defaults, CRAPy returns `continue` for the untouched file and lets some naive E1b feature implementations pass the ratchet.

The [refactoring comparison](run.py) still uses the default policy.

The MCP tools `analyze_path` and `explain_function` cannot accept a policy file. If any pending trial uses MCP, [the runner](agents.py) stops before calling Claude, even when another mode comes first. The offline `--agent fake` runs all three modes without calling MCP and scores each edit with the same strict CLI policy.

## E8 feedback study

Run [feedback.py](feedback.py) from the CRAPy root with an authenticated Claude Code CLI. Give each task a directory with `repo/`, `hidden/` and a `task.json` containing `id`, `file`, `request` and `test`. The test command must discover the public and hidden suites separately.

```sh
cargo build --locked
python3 benchmark/feedback.py --tasks /path/to/tasks --out /path/to/run \
  --crapy target/debug/crapy --model claude-sonnet-5-6 --repeats 2
```

The runner rotates four arms and runs each task twice per arm by default. Each trial gets a fresh checkout and Claude session with `SHELL=/bin/bash`, $1 and 900 seconds. The common prompt ends with "Run `./check` before you start and again before you finish, and fix what it reports."

| Arm | Prompt | What `./check` runs |
| --- | --- | --- |
| `none` | Common prompt | Original public tests only |
| `sentence` | Common prompt plus "Leave the code you touch easy to maintain." | Original public tests only |
| `crapy` | Common prompt | Public tests and CRAPy with default limits, without extraction hints |
| `hints` | Common prompt | Public tests and the same CRAPy checks with extraction hints |

The `crapy` arm uses the default policy. Only the `hints` arm passes `--config` with a private policy that sets `hints = true`. The runner keeps the file outside the task checkout and blocks agent access.

Rerun the same command to resume. Under `--out`, the runner appends one line per trial to `records.jsonl`. Each record includes `prompt_sha256`, the hash of the prompt Claude received. The runner saves the final code in `final/<task>-<repeat>-<arm>/` and the raw Claude transcript in `streams/<task>-<repeat>-<arm>.jsonl`.

After all trials finish, sign in to Claude Code and Codex and use the same directories to run the blind comparison.

```sh
python3 benchmark/feedback_judge.py --tasks /path/to/tasks --out /path/to/run
```

Opus and Astra see each pair of distinct passing solutions in both orders. A change of winner counts as a tie for that judge. Only a solution that passes both test suites can win. Rerun the command to resume from `votes.jsonl`. The judge writes pass counts and per-task scores to `summary.json` once all votes are in.

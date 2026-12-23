# E1b. Choosing an agent entry point without naming the rule

E1b was **inconclusive**. Neither [E1](e1.md) nor E1b found a reason to change the default for CR-016. Keep the CLI with a Skill. It is the simplest option and Sonnet loaded the Skill on its own whenever it was available in E1b.

| Mode | Solved | Debt | Feature | Tokens | Total seconds |
| --- | ---: | ---: | ---: | ---: | ---: |
| CLI with a Skill | 15 of 15 | 6 of 6 | 9 of 9 | 219,291 | 215.178 |
| Hook | 15 of 15 | 6 of 6 | 9 of 9 | 187,369 | 317.148 |
| MCP | 14 of 15 | 5 of 6 | 9 of 9 | 337,606 | 203.679 |

Time includes setup. Tokens include input, output and cache writes and exclude cache reads. All three modes had zero regressions and zero missed edits.

## Decision under the E1 rule

The hook tied the Skill on all 15 tasks. MCP had 14 ties, one loss and no wins. The Skill solved every task, so neither alternative could solve 15% more. The [E1 rule](../docs/plans/validation.md#e1-choose-an-agent-entry-point) then requires at least 40% less time or token use without solving fewer tasks. The hook used 14.6% fewer tokens and took 47.4% longer. MCP took 5.3% less time but used 54% more tokens. The differences also exceeded the 5% threshold for selecting the CLI on simplicity alone.

The only loss was a scoring artifact. In run 19 on `rs-02-roastery`, Sonnet used MCP and inlined the private helper `label` into `bag`. The tests passed and CRAPy found nothing in the file. The [scorer](../benchmark/agent_suites.py) requires every target function to remain in the file, so the missing `label` made the run count as unsolved. The replay keeps that score.

## What Sonnet saw

Unlike E1, the [E1b tasks](../benchmark/agent-tasks-e1b/) omitted the rule names. Sonnet loaded the Skill in 15 of 15 runs, up from 14 in E1. It called CRAPy tools in 15 of 15 MCP runs, up from 5.

In hook mode Sonnet had no CRAPy results before editing. Across 38 calls, the hook returned feedback in three of 15 runs. It flagged existing debt in runs 3 and 5. In run 30, a feature task on `rs-05-observatory`, the first edit raised the boolean operator count in `observable` from three to four. Sonnet cited the warning and extracted two helpers. The other eight feature runs in hook mode received no feedback. Across all three modes, none of the 27 final feature edits worsened a CRAPy limit.

Run 30 was also the slowest at 133 seconds. Bash waited for `cargo test` until its 120-second timeout. The three hook calls took 1.09 seconds in total. The replay counts the full wait.

## What E1 and E1b tell CR-016

Sonnet solved all 15 E1 tasks and 12 of 15 E1b tasks in hook mode without receiving any CRAPy feedback. On these small tasks Sonnet usually needed no help from CRAPy. The benchmark review flagged `py-03`, `py-04`, `rs-05` and `ts-04` as weak tests of the differences between modes because the natural solution also meets the limits.

Neither study included a group without CRAPy, so we cannot tell whether the instruction to "keep CRAPy clean" would have sufficed on its own. The studies also leave open whether CRAPy helps in larger repositories, on longer tasks or with weaker models.

## Replay

Run `python3 -I tests/acceptance/cr015b.py -v` from the repository root to verify the digest and recompute the totals, paired outcomes, solved counts by task kind and decision from the [45 records](e1b.json).

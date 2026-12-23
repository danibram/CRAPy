---
name: crapy
description: Review Git changes with CRAPy before committing. Catch identical branches, deep nesting and overly complex functions. Show which lines need attention and check the fix without flagging unchanged code.
---

# Catch messy code before your agent says "done"

CRAPy checks your Git diff for overly complex functions, deep nesting and branches that do the same thing. This skill teaches your agent to find the first problem it introduced, explain it and check the fix. **Existing issues only count if they get worse.**

Suppose your tests cover only standard shipping. They still pass when an edit accidentally gives express shipping the same price. CRAPy points your agent to [the exact line](https://github.com/danibram/CRAPy/blob/main/examples/review/shipping.ts#L2).

```text
shipping.ts:2 shippingCost  identical_branches 0 -> 1 (limit 0)
```

The agent can now ask what express shipping should cost and add a test for it.

## Try it

[Install the CRAPy CLI](https://github.com/danibram/CRAPy#run-it) separately. With Homebrew, run `brew install danibram/tap/crapy`. CRAPy runs locally across 19 languages and needs no API key.

> Use CRAPy to review my changes against HEAD. Show me the first problem I introduced and suggest the smallest fix.

## What changed in our tests?

In [12 small Python and TypeScript tasks](https://github.com/danibram/CRAPy/blob/main/research/feedback.md), Claude Sonnet passed every test. With test results alone, it left a function over the complexity limit in 33 of 36 runs. When we added CRAPy's complexity check, that figure dropped to 0 of 36.

## How to review a change

If `crapy` is missing, point the user to the installation instructions above and stop. If the user asked only for a review, explain the finding and suggest a fix without editing files.

Run this from the Git root. If `HEAD` might change, use the same `--diff=<sha>` for both checks.

```sh
crapy . --diff=HEAD --ratchet
```

| Exit | Verdict | What to do |
| --- | --- | --- |
| 0 | `continue` | Proceed. No violation appeared or grew. |
| 1 | `review` | Run `crapy <file> --explain` on the file with the first new or worsened violation. Cite the rule and `file:line` from the comparison. |
| 2 | `unverified` | Report the CLI error and the missing evidence, such as a base commit. Never count this as a pass. |

## When editing code

Check the edited path against the base before and after your edit. Explain the first new violation at its evidence line. Fix the behavior, run the relevant tests and compare again. If the check is unverified, report the missing evidence. Do not relax the policy to pass.

Follow an extraction hint only if you can give the block a meaningful name. Check the inferred inputs, outputs and side effects. Preserve early returns in the caller. Run the tests and compare again. Stop splitting once both functions meet the limits.

---
name: crapy
description: Review Git changes with CRAPy before committing. Catch identical branches, deep nesting and overly complex functions. Show which lines need attention and check the fix without flagging unchanged code.
---

# CRAPy

## 1. Catch what passing tests miss

Review your own changes before you say "done". CRAPy compares your working tree with a Git commit. It shows you which functions grew too complex, where conditions nest too deeply and which branches do the same thing.

**Check the diff, explain the first regression and verify the fix.** Existing issues only count if they get worse.

For example, the tests for standard shipping still pass after an edit gives express shipping the same price. CRAPy flags [the condition that stopped affecting the price](https://github.com/danibram/CRAPy/blob/main/examples/review/shipping.ts#L2).

```text
shipping.ts:2 shippingCost  identical_branches 0 -> 1 (limit 0)
```

## 2. Review a change

[Install the CRAPy CLI](https://github.com/danibram/CRAPy#run-it) separately. With Homebrew, run `brew install danibram/tap/crapy`. CRAPy runs locally across 19 languages and needs no API key.

If the CLI is missing, show the installation instructions and stop.

### Compare against Git

Run this from the Git root before editing. Record any existing findings so you can distinguish them from your own changes. If `HEAD` might move, use the same `--diff=<sha>` throughout.

```sh
crapy . --diff=HEAD --ratchet
```

Use the **comparison** verdict. The full scan can still say `review` because of problems that predate the change.

| Exit | Verdict | Next step |
| --- | --- | --- |
| 0 | `continue` | No violation appeared or grew. Run the relevant tests before reporting success. |
| 1 | `review` | Inspect the first new or worsened finding. |
| 2 | `unverified` | Report the error and what prevented verification. Never count this as a pass. |

### Explain the first regression

Run `crapy <file> --explain`. Cite the rule, file and line. Explain how the change affects behavior or makes the code harder to follow. If the user asked only for a review, suggest a fix and stop there.

For the shipping example, run `crapy shipping.ts --explain` and explain the result in plain English.

> At `shipping.ts:2`, both branches of `shippingCost` now return the standard rate. The `express` flag has no effect. CRAPy flagged `identical_branches`. Check the expected express rate and test both options on the same order.

### Fix and verify

Check the edited path against the base before and after your edit. Explain the first new violation at its evidence line. Fix the behavior, run the relevant tests and compare again. If the check is unverified, report the missing evidence. Do not relax the policy to pass.

For identical branches, check the intended behavior before deleting a branch. For deep nesting, look for an early return that preserves side effects. If you extract a helper, name the operation it performs and check which values it reads and writes.

Repeat the comparison after each fix. Report the before and after values, the tests you ran and any findings that remain.

## 3. Try it on your diff

> Use CRAPy to review my changes against HEAD. Show me the first problem I introduced and suggest the smallest fix.

### What changed in our tests?

In [12 small Python and TypeScript tasks](https://github.com/danibram/CRAPy/blob/main/research/feedback.md), Claude Sonnet passed every test. With test results alone, it left a function over the complexity limit in 33 of 36 runs. When we added CRAPy's complexity check, that figure dropped to 0 of 36.

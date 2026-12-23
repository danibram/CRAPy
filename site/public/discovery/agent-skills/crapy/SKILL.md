---
name: crapy
description: Use the CRAPy CLI to check whether a working tree edit introduces or worsens a policy violation against a Git base.
---

# Check edits with CRAPy

Check the edited path against the base before and after your edit. Explain the first new violation at its evidence line. Fix the behavior, run the relevant tests and compare again. If the check is unverified, report the missing evidence. Do not relax the policy to pass.

If `crapy` is not installed, ask the user to [install it](https://github.com/danibram/CRAPy#run-it) and stop here.

Run this from the Git root. If `HEAD` might change, use the same `--diff=<sha>` for both checks.

```sh
crapy . --diff=HEAD --ratchet
```

| Exit | Verdict | What to do |
| --- | --- | --- |
| 0 | `continue` | Proceed. No violation appeared or grew. |
| 1 | `review` | Run `crapy <file> --explain` on the file with the first new or worsened violation. Cite the rule and `file:line` from the comparison. |
| 2 | `unverified` | Report the CLI error and the missing evidence, such as a base commit. Never count this as a pass. |

Follow an extraction hint only if you can give the block a meaningful name. Check the inferred inputs, outputs and side effects. Preserve early returns in the caller. Run the tests and compare again. Stop splitting once both functions meet the limits.

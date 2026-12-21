---
status: proposed
date: 2026-12-20
---

# ADR-0001. Let Rust decide whether a change needs review

A team with existing debt needs to know whether an edit made the code worse. Keep the current whole-path check as the default. Add an opt-in comparison in the Rust library so a developer, an agent and CI can ask the same question about the same two snapshots.

## Why a second decision matters

Consider a repository with an unchanged `shippingCost` violation. A contributor adds a fifth parameter to `cost`, then a sixth. The [default policy](../reference.md#configure-a-decision) allows five. CRAPy 0.2.1 returns `review` on both scans because `shippingCost` still fails. A change review must distinguish the two edits without hiding that debt.

The [Action comment](../action.md#what-changed-since-the-previous-check) answers a different question. It compares with a previous bot report, retains up to 100 functions and skips ambiguous names. A first run, a fork or a rerun can have different comment history for the same source. Comments cannot decide the exit code.

## Decision

1. Keep [analysis](../../src/lib.rs) and [policy evaluation](../../src/health.rs) independent of Git and transport. A caller supplies the base and candidate inputs. Run both through the same engine, policy and health model. Compare measurements before display rounding.
2. Add a separate change report. Keep each scan's verdict intact. The comparison identifies the functions an edit touches, matches them across snapshots and reports which limits got worse. The CLI, a local Model Context Protocol server and any future Action integration consume that result. None recomputes policy.
3. Make the ratchet opt-in. A new violation or an increase in an existing violation triggers `review`. An improvement elsewhere cannot cancel it. A smaller margin inside the limit is advice only. Missing required evidence or ambiguous identity takes precedence and yields `unverified`.
4. Keep Git churn, structural health, experimental measures and agent suggestions out of the decision. Churn ranks findings so a shallow clone cannot change a verdict. Keep v2 as the default throughout 0.x. Require a separate decision and [fresh evidence](../plans/validation.md#e6-compare-v3-with-v2) to promote v3.

## Trade-offs

- Scanning two revisions costs more than reading a comment. It lets local and CI checks agree without write access to a pull request. Start with a Git revision, not a second file format that can go stale.
- Filtering whole-file failures would catch unchanged siblings. Comparing only the health score would let one improvement hide a new violation. Matching by line number would treat an inserted header as a rewrite.
- A conservative matcher can return `unverified` for a legitimate move. Report the ambiguous candidates rather than guessing. The [v0.3 cases](../plans/v0.3.md#check-the-decision-table) define what callers can rely on.
- An agent can choose how to fix a finding. CRAPy does not run a model, modify the checkout or require a network service to reach a verdict. Keep training, calibration and agent comparisons offline from the scanner.

## Delivery

The [source roadmap](https://crapy-roadmap-v0-3-wbuv.pages.grok.bot/) leaves release order and packaging open. Start with the [v0.3 change review and agent plan](../plans/v0.3.md). Use the [validation plan](../plans/validation.md) to decide which candidates enter the [v0.4 through v1.0 plan](../plans/v0.4-v1.0.md). These are proposals, not features of 0.2.1.

# CRAPy 1.0 ticket index

[ADR-0001](../adr/0001-change-review.md) defines the decision. Follow the [v0.3 plan](v0.3.md), [later milestones](v0.4-v1.0.md) and [experiment protocols](validation.md). Wuwei project `crapy` tracks status. This index describes work, not completed features.

## Verification contract

Run each ticket on its prerequisites. Inspect the named result and a negative control, not just the command status. For Rust, run `cargo test --locked -j 2 --test SUITE crNNN_` with the suite in the last column and the three digits of the ticket. For CR-004, run `cargo test --locked -j 2 --lib --test compare cr004_` to include the Windows path simulation. For CR-005, run `cargo test --locked -j 2 --lib --test git cr005_` to include the simulated differences in rule lookup between volumes. Require at least one passing test, no failures and no ignored cases in each target.

For a study, implement and run `python3 -I tests/acceptance/crNNN.py -v` against pinned inputs. Recompute the reported decision and reject a tampered input. Do not treat missing votes, absent reports or unimplemented test targets as success.

For every code patch, keep a separate GPT-6.3 Astra review tied to the exact tested bytes. Reopen on changes. A passing experiment check can validate a decision to defer. It cannot authorize publication. CR-055 ends at the local release candidate. CR-059 and CR-060 verify separate human-approved external actions.

## v0.3 · PR-1

Compare policy violations without changing whole-path analysis.

| Ticket | After | Acceptance | Suite |
| --- | --- | --- | --- |
| CR-001 · Compare policy limits on a pair | None | Use raw measurements for all seven structural and six optional bounds. Five parameters pass, six to seven regresses, seven to six does not. Cover minimums, missing required data on either side, additions, warnings and opposing changes. Verify real parsed functions and the evidence line. Treat non-finite required readings as missing on each side. | `compare` |
| CR-002 · Select touched functions | CR-001 | Intersect old and new ranges with functions once. Cover nested edits, deletion-only hunks, a shifted header and untouched siblings. Invalid ranges cannot silently drop a change. | `compare` |
| CR-003 · Match function identities | CR-002 | Match unique scope and name after explicit path mappings. Prove intact moves using unique fingerprints. Test duplicate names, true additions, removals and ambiguous edited overloads. A tie yields unverified with candidates. | `compare` |
| CR-004 · Return a change report | CR-003 | Reject incompatible policy, scope, model or engine and incomplete scans. Preserve both scan verdicts, base identity, raw changes and errors in stable order. Run the entire ADR decision table, including an empty diff versus a zero-function scan. | `compare` |

## v0.3 · PR-2

Let CI and developers compare the same two snapshots without modifying the checkout.

| Ticket | After | Acceptance | Suite |
| --- | --- | --- | --- |
| CR-005 · Read an immutable Git base | CR-004 | Resolve HEAD or the given ref once. Compare committed paths to staged, unstaged and untracked files. Test spaces, renames, ignored files and an unresolved ref. Compare index and tree bytes before and after. | `git` |
| CR-006 · Expose an informational diff | CR-005 | Add --diff and --diff=<ref>. Report candidate and comparison separately. Plain JSON remains identical. Unchanged debt still returns 1 in informational mode. Invalid bases return 2 without a network fetch. | `cli` |
| CR-007 · Opt into the regression exit code | CR-006 | Require --diff for --ratchet. Reproduce exit codes 1,1,1 with a sixth parameter and 1,1,0 after reverting it alongside legacy debt. Require 2 for incomplete inputs. Check both cargo crapy and crapy. | `cli` |
| CR-008 · Keep coverage revisions separate | CR-007 | Accept repeatable --base-coverage. Reject ambiguous mappings and missing required evidence on either side. Use the discount fixture to check that no candidate data leaks into the base. | `cli` |
| CR-009 · Rank changed paths by churn | CR-006 | Use at most 100 first-parent commits ending at the base. Show the inspected count, shallow history, zero for added paths and null for unavailable history. Reverse input order and verify stable ranking without verdict changes. | `git` |
| CR-010 · Prove parity in local and CI checks | CR-008, CR-009 | Compare identical trees with explicit merge-base in a fresh checkout. Test a fork without comment writes, a rerun and a truncated comment. Keep action-v1.1.0 unchanged. Exercise all six demo scenarios without flags. | `git` |

## v0.3 · PR-3

Provide the same evidence in a terminal and a read-only agent session.

| Ticket | After | Acceptance | Suite |
| --- | --- | --- | --- |
| CR-011 · Start a local stdio server | CR-010 | Initialize MCP, list tools, reject malformed requests without ending the session and keep logs off stdout. Preserve the ./mcp directory and cargo wrapper. Reject paths and symlinks outside the selected root. | `mcp` |
| CR-012 · Expose analyze_path and explain_function | CR-011 | Compare tool results to JSON and explain output for shippingCost. Test nested selection, tied lines, partial scans, bounded output and an edit during the same session. Pagination must not change the decision. | `mcp` |
| CR-013 · Expose compare_changes | CR-012 | Compare the same base and candidate via stdio and CLI. Exercise missing refs, coverage, a failing edit and its repair. Return unverified as a domain result, not a transport failure. | `mcp` |
| CR-014 · Ship a CLI Skill and project templates | CR-010 | Run copyable AGENTS.md and CLAUDE.md recipes on passing, failing and incomplete fixtures. Check fallback without MCP and confirm no installation changes the caller's configuration. | `agents` |
| CR-015 · E1 compare three agent workflows | CR-013, CR-014 | Run 15 matched tasks in three modes, including a trial PostToolUse hook and compact output with fix hints. Check all 45 records, tests, regressions, setup, time and tokens. Apply E1 and record the selected default or an inconclusive outcome. | study |
| CR-016 · Publish only the supported agent path locally | CR-015 | Use E1 to choose the documented default. Exercise the chosen mode and CLI fallback. Keep a losing prototype out of the release and reject undocumented tool exposure. No global hook changes. | `agents` |

## v0.3 · PR-4

Offer a tested route without Rust and retain Cargo and Windows instructions.

| Ticket | After | Acceptance | Suite |
| --- | --- | --- | --- |
| CR-017 · Verify prebuilt installation | None | Test an empty prefix, a custom directory and bad checksums against local archive fixtures. Prove both commands work without Rust on supported platforms. Archive OS logs and verify the Windows instructions separately. | `install` |
| CR-018 · Lead with the installer and real review | CR-017 | Render both language guides. Require the no-Rust instructions before Cargo, a pinned CI alternative, a working PR 2 source link, alt text and a real screenshot showing CRAP 12 to 3. Replay both shipping examples. | `guide` |
| CR-019 · Prepare a Homebrew formula | CR-017 | Validate versioned assets and checksums. Capture a clean local brew install, version and uninstall. Fail on mismatch. Do not publish a tap or advertise an untested command. | study |
| CR-020 · Decide whether npx is needed | CR-018, CR-022 | Require a recorded Node-only blocker and a maintainer before packaging. If justified test platform selection, checksum rejection and exit parity. Otherwise record deferral with pilot evidence. Do not publish to npm. | study |

## v0.3 · E4

Freeze the pilot before tuning rules and preserve the CLI contract at the first release boundary.

| Ticket | After | Acceptance | Suite |
| --- | --- | --- | --- |
| CR-021 · Lock five independent pilot projects | None | Validate the five E4 SHAs and language coverage against calibration locks, aliases and duplicate bodies. Pin exclusions, replacement rules, label rubric and seed. Never execute third-party builds. | study |
| CR-022 · E4 measure the baseline and v0.3 | CR-021, CR-010 | Compare pinned 0.2.1 and v0.3. Recount 100 blind labels, failures and parsed over eligible files per language. Preserve disagreements. Apply 70 actionable and 99% per-language thresholds. Mark recalibration above 35% noise. | study |
| CR-063 · Fix the measurement faults E4 found | CR-022 | Keep `else if` branches at the same nesting depth and exclude Python docstrings from code lines. Parse TypeScript variance annotations and `using` as an identifier. Verify minimal examples and recheck the seven rejected files. Keep all limits unchanged. | `measurement` |
| CR-064 · Recalibrate the default limits | CR-063 | Use the first 100 labels only to form hypotheses. Choose projects absent from every prior study and registry. Before labeling, fix the rule for changing each limit. Recheck studies that used the old measurements. Validate the new limits on fresh projects under E4. Require at least 70 actionable findings out of 100 and 99% parsed in each language. Recalibrate again above 35% noise. | study |
| CR-023 · Check v0.3 release readiness | CR-010, CR-016, CR-018 | Run Rust checks, Action tests and CLI fixtures for 0, 1 and 2. Compare legacy JSON and confirm v2 stays default. Verify a local package and migration guide. No tag or publication. | `release` |

## v0.3 · E7

Measure alternative CI integrations before adding another supported format.

| Ticket | After | Acceptance | Suite |
| --- | --- | --- | --- |
| CR-061 · E7 compare Checks, comments and SARIF | CR-010 | On three legacy repos including one without Code Scanning, compare setup, permissions and inline evidence. Test a stale versioned baseline, one new violation and both pre-commit and Lefthook parity. Require setup below five minutes and zero historical alerts. Retain Checks if no gain. | study |
| CR-062 · Decide which CI integrations to support | CR-061 | Apply the E7 decision to each candidate. Require reproducible SARIF locations, outdated-baseline rejection and hook exit parity before adoption. Keep losing paths out of the supported CLI. Document retained Checks behavior and CI permissions. | `compatibility` |

## v0.4 · AST

Report actionable evidence without changing default scores or verdicts.

| Ticket | After | Acceptance | Suite |
| --- | --- | --- | --- |
| CR-024 · Configure opt-in rule diagnostics | CR-023, CR-022 | Withdrawn by CR-034. See the [study results](../../research/rules.md). | withdrawn |
| CR-025 · Detect swallowed errors | CR-024 | Withdrawn by CR-034. See the [study results](../../research/rules.md). | withdrawn |
| CR-026 · Distinguish stubs from comments | CR-025 | Withdrawn by CR-034. See the [study results](../../research/rules.md). | withdrawn |
| CR-027 · Detect TypeScript as any casts | CR-026 | Withdrawn by CR-034. See the [study results](../../research/rules.md). | withdrawn |
| CR-028 · E2 measure artificial fragmentation | CR-023 | Add 8 to 10 pairs with equal behavior. Verify both oracle results, worst health and total loss. Require 80% detection and 80% genuine gains. Reject above 15% false positives. | study |
| CR-029 · Gate redundant wrapper warnings | CR-027, CR-028 | Withdrawn by CR-034. See the [study results](../../research/rules.md). | withdrawn |
| CR-030 · Report possible module orphans | CR-029 | Limit detection to JS and TS --context output. Exclude public entry points, re-exports, dynamic and unresolved imports. Never claim unused symbols from module-only evidence. | `orphans` |
| CR-031 · Extend supported constructs to Go, Python and Rust | CR-030 | Withdrawn by CR-034. See the [study results](../../research/rules.md). | withdrawn |
| CR-032 · E5 evaluate near clones and coupling | CR-030 | Compare exact, normalized and edited cross-file clones on five documented projects. Recount blind labels, boilerplate errors and fan-in and fan-out. Apply the E5 twofold gain and false-positive cutoffs. Keep results advisory. | study |
| CR-033 · Assess monorepo policy overrides | CR-022 | Measure separate invocations on a mixed project. Require a reproducible mismatch before proposing overrides. Test conflicts between language and subtree settings and baseline compatibility or record why the single policy suffices. | study |
| CR-034 · E4 validate v0.4 warnings | CR-031 | Repeat blind sampling separately per rule. Verify denominators and counterexamples. Disable noisy candidates and report the decision per rule without promoting a warning to blocking. | study |
| CR-035 · Check v0.4 release readiness | CR-034, CR-032, CR-033, CR-067, CR-068, CR-069, CR-070 | Run all default and opt-in cases. Compare 0.3 output with rules disabled. Verify supported-language docs, exclusion decisions and a local package without changing the default model. | `release` |

## v0.4 · Feedback

| Ticket | After | Acceptance | Suite |
| --- | --- | --- | --- |
| CR-065 · Say what to change | CR-064 | For each flagged function, use the syntax tree with no model to identify the lines that contribute the most complexity. Show which block to extract, how much complexity would remain in the function and how many values enter and leave the block. Say when no extraction helps. Verify that text, JSON and comparison reports agree and that scores and verdicts stay unchanged. | `hints` |
| CR-066 · Measure whether the feedback improves code | CR-065, CR-028 | Run [E8](validation.md#e8-measure-whether-the-feedback-improves-code) on the same tasks with the same model and budget in three arms: without CRAPy, with CRAPy alone and with CRAPy plus hints. Fix the decision rule before running. Require passing tests and have two models compare final code in pairs, blind to the arm. Publish the outcome even if the hints show no improvement. In that case, make no improvement claim for 1.0. | study |
| CR-067 · Parse everyday TypeScript | CR-064 | Across 30 pinned projects, verify that the parser now rejects 18 of 9,624 files, down from 76. Require identical results for every file the parser already accepted. Broken code must still return `unverified`. | `parse_typescript` |
| CR-068 · Parse more everyday TypeScript | CR-067 | Accept imported types with suffixes, null characters in text, [tagged templates with array types](../../tests/parse_templates.rs) and comparisons with a variable named `unique`. Fail if the parser rejects any file it previously accepted. Broken code must still return `unverified`. | `parse_typescript_2` |
| CR-069 · Make extraction hints optional | CR-066 | Compute and show hints only with `hints = true`. Keep findings, verdicts and exit codes unchanged. On the [300-module bundles](../../tests/hints_bundle.rs), require scans with hints to take less than four times as long as scans without them. | `hints_optin` |
| CR-070 · Scan directories in parallel | CR-067 | Divide files among available cores. Repeated scans must produce the same report byte for byte, with files and errors in path order. | `parallel_scan` |

## v1.0 · Stable

Freeze compatibility and validate real consumers before a release candidate.

| Ticket | After | Acceptance | Suite |
| --- | --- | --- | --- |
| CR-051 · Freeze public CLI and Rust contracts | CR-035, CR-062, CR-066 | Compile a clean downstream Rust consumer and compare exact JSON examples, option help, errors, model and parser versions. Exercise every exit code, disabled feature and the migration path from 0.2.1. | `compatibility` |
| CR-052 · Verify CI and editor compatibility | CR-051 | Replay the six demos, a fork without comment writes, a missing Git checkout, comment reruns and the chosen E1 workflow. Check comparable base and head outcomes and documented permissions. | `compatibility` |
| CR-053 · E4 confirm on the release candidate | CR-052, CR-034, CR-064 | Recount 100 fresh blind judgments across five to ten independent repos. Require at least 70 actionable and 99% parsed in each language. Fail the launch gate on insufficient evidence, with separate parser and noise counts. | study |
| CR-054 · Rehearse release and rollback | CR-052, CR-019, CR-020 | Build locked packages and validate platform manifests, checksum rejection, Windows path and downgrade to the prior binary. Check the CI dry-run plan and document irreversible registry actions. Do not tag or publish. | `release` |
| CR-055 · Prepare the 1.0 release candidate | CR-054, CR-053 | Require passing release evidence and Astra review for every included patch. Run the whole suite, compare packaged binaries to frozen contracts and confirm version alignment across Cargo, lockfile, Action and guides. Stop before any external write. | `release` |

## v1.0 · Launch

Prepare reproducible public evidence without publishing automatically.

| Ticket | After | Acceptance | Suite |
| --- | --- | --- | --- |
| CR-056 · Prepare a reproducible model benchmark | CR-053 | Require identical prompts, budgets, oracles and starting revisions. Replay recorded outputs offline and check failures as well as scores. Verify redistribution rights and separate model calls from CRAPy. | study |
| CR-057 · Record a real agent fix | CR-055 | Verify a 15 to 20 second recording shows the selected E1 mode, a real finding, the edit, tests and a clear recheck. Inspect timestamps, transcript, source revisions and redactions. | study |
| CR-058 · Draft the technical announcement | CR-056, CR-057 | Validate links to methods, known limitations, failure cases and the approved recording. Compare every numerical claim with the pinned reports. Leave the Show HN submission unpublished. | study |
| CR-059 · Verify approved release artifacts | CR-055 | Require explicit release approval before any publication. A read-only verifier checks the approved SHA, signed-off tag, crate, archives and checksums against the candidate. Missing live artifacts block completion. No automated publishing. | study |
| CR-060 · Verify the approved launch | CR-058, CR-059 | Require separate publication approval. Compare public benchmark and announcement links to the reviewed artifacts, check the installed version and replay a real smoke case. Retain the report or mark launch pending. Never send on behalf of the operator. | study |

## After 1.0

### v0.5 · Mutation

Preserve classic CRAP while exposing evidence from mutation reports.

| Ticket | After | Acceptance | Suite |
| --- | --- | --- | --- |
| CR-036 · Define the mutation evidence model | CR-059 | Test stable tool, run, ID, path, span and status fields. Reject aggregate-only reports, conflicting duplicates and invalid spans. Count unsupported, skipped, timeout, invalid and uncovered outcomes separately. | `mutation` |
| CR-037 · Read cargo-mutants reports | CR-036 | Use a pinned Rust report with killed, survived, invalid and timeout outcomes. Check exact normalized locations and counts. Reject unknown schema and incomplete run evidence. | `mutation` |
| CR-038 · Read Stryker reports | CR-037 | Validate JS and TS zero-based columns, path mapping and uncovered outcomes with versioned fixtures. Reject aggregate and mismatched input. Verify the scanner never launches Stryker. | `mutation` |
| CR-039 · Evaluate mutmut source attribution | CR-038 | Parse a pinned Python export only when identities and spans are available. If unavailable, reject unsupported versions explicitly and document why. Never spread a suite score over functions. | `mutation` |
| CR-040 · Assign one mutant to one function | CR-039 | Resolve paths independently of line coverage. Choose the unique innermost scope. Report ambiguous suffixes, unmatched spans and duplicates. Prove no nested mutant contributes twice. | `mutation` |
| CR-041 · Show adjusted CRAP alongside classic CRAP | CR-040 | At complexity 3 and full line coverage check classic 3, adjusted 6.796875 for one kill in four and 3 for all kills. A zero denominator has no score. Verify optional JSON and the high-line low-kill diagnostic. | `mutation` |
| CR-042 · Require comparable mutation evidence on demand | CR-041 | Check optional absence, supplied malformed input, missing required input on either revision and mismatched tool settings. Unverified beats review. Confirm max_crap still uses line coverage only. | `mutation` |
| CR-043 · E3 compare weak assertions with survivors | CR-040 | Verify provenance for 100 human and 100 generated tests in three or four repos. Recompute target-level precision and false positives on human negatives. Apply E3. Reject an uncorrelated detector. | study |
| CR-044 · Check v0.5 release readiness | CR-042, CR-043 | Replay discount with and without mutation data. Check versioned fixtures, unchanged legacy JSON, no tool execution and a local package. Separate parsing cost from report generation and list unavailable formats. | `release` |

### v0.6 · Scoring

Require new evidence before changing any default.

| Ticket | After | Acceptance | Suite |
| --- | --- | --- | --- |
| CR-045 · Inventory v3 coverage and fallbacks | CR-044 | Check 19 language families and TSX separately with manual counts. Verify applied_health_model for global, language-specific and fallback paths. Record unsupported constructs instead of assigning zeros. | `experimental` |
| CR-046 · Extend one verified collector at a time | CR-045 | Select the first missing grammar from the inventory. Test positive and negative syntax, all 11 counts and parity with manual examples. Keep v2 fallback where evidence is incomplete. Require the same checks for each further grammar. | `experimental` |
| CR-047 · E6 replay the four human outcomes | CR-045 | Reproduce the published v2 and v3 results before fitting. Freeze candidate weights offline. Require three wins in four and no loss on Java verification. Exclude the unsigned 291-function protocol from human evidence. | study |
| CR-048 · Review Java objective estimates | CR-047 | Separate file-level outcomes from method measures. Compare held-out estimates with a size baseline. Keep compatible fields or provide a migration proposal. Reject cross-language extrapolation without labels. | study |
| CR-049 · Decide whether to commission independent validation | CR-047, CR-046 | On E6 failure preserve v2. Otherwise freeze a blinded out-of-project protocol and record real votes or explicitly mark them missing. No study without votes can promote v3. Keep v2 for 0.x. | study |
| CR-050 · Check v0.6 release readiness | CR-048, CR-049 | Verify v2 remains default, NPath cannot block and v3 stays explanatory without independent evidence. Replay the benchmark, verify fallback and prepare a local package. | `release` |

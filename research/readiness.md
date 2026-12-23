# Release readiness

We published [CRAPy 1.0.0](https://github.com/danibram/CRAPy/releases/tag/v1.0.0) on 2026-12-23. It includes the work planned for v0.3 and v0.4, which had no releases of their own. The [Homebrew tap](https://github.com/danibram/homebrew-tap) installs it too. We have not published an npm package.

| Ticket | Decision | Evidence |
| --- | --- | --- |
| CR-020 · npx | Deferred | Neither the binary nor any installation we tested required Node. Both [install.sh](../install.sh) and the [local Homebrew formula](homebrew.md) worked without it. Nobody volunteered to maintain an npm package. |
| CR-023 · v0.3 | Ready | At `6edb04a`, formatting and Clippy passed, along with 249 Rust tests, 34 with MCP and 9 Action script tests. The fixed example returned 0, the review example 1 and a missing path 2. The local package included the [strict policy](../docs/migration.md#keep-the-earlier-crapy-limits). The default model stayed at v2. |
| CR-035 · v0.4 | Ready | We withdrew [four rules](rules.md). Three missed the 70% threshold for actionable warnings, and the fourth produced only two warnings in ten new projects. We kept only exact copies because [renamed and edited matches](near-clones.md) had false positive rates of 54% and 52% in boilerplate. [Extraction hints](feedback.md) remain opt-in because the two AI judges preferred code written with findings alone on 9 of 12 tasks. |
| CR-059 · 1.0.0 | Published | [The release run](https://github.com/danibram/CRAPy/actions/runs/51322952689) built commit `5818ea3` on five platforms and passed its tests on each. All five archives match `SHA256SUMS`. On an arm64 Mac, `install.sh` and `cargo install crapy --locked` both installed 1.0.0. `action-v1.2.0` returned the expected verdicts [on Ubuntu 24.04](https://github.com/danibram/CRAPy/actions/runs/51338811584). |

The v0.3 check in `readiness-0.3.md` found no missing JSON fields against 0.2.1 under the strict policy. CR-063 corrected three nesting findings in `src`.

[tests/compatibility.rs](../tests/compatibility.rs) replays [13 example scans from the published 0.2.1 binary](../tests/contracts/cli-0.2.1.json) under that policy. It checks that exit codes and all JSON values except `version` match. Only `policy.code_lines_min_cognitive`, `policy.warn` and `warnings` are new.

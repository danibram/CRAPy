# Live pull request examples

Each [demo PR](../../README.md#live-pull-requests) changes an isolated example. Open **Files changed** for the edit and **Checks** for the result. The pull request descriptions record the CLI output on both revisions. The [workflow](../../.github/workflows/demo.yml) analyzes the PR snapshot and returns the CLI exit code. A red check is intentional for the examples that request review or lack required data.

From the root of your checkout, build once and run a scenario on the current revision.

```sh
cargo build --locked --bin crapy
CRAPY_BIN=target/debug/crapy python3 .github/scripts/demo.py go
```

Choose `typescript`, `javascript`, `go`, `python`, `rust` or `cycle`. On `main` you get the original result. Check out the corresponding demo branch to see the change. Each PR also shows the direct CLI command, which needs no Python.

The coverage files contain hand-written LCOV records for the examples. They let you change the recorded coverage independently of the source. The Go example uses a deliberately low warning limit to demonstrate a passing check. The TypeScript import cycle affects only the context report.

# Live pull request examples

Each [demo PR](../../README.md#live-pull-requests) links to the first bot report, the commit that fixes the issue and the passing report. Open **Conversation** to see both comments. The [workflow](../../.github/workflows/demo.yml) runs the published action with `comment: per-commit`. The latest check passes in all six examples.

To compare both revisions, follow the commands in the PR description. You can also run the example from the root of your checkout.

```sh
cargo build --locked --bin crapy
CRAPY_BIN=target/debug/crapy python3 .github/scripts/demo.py go
```

Choose `typescript`, `javascript`, `go`, `python`, `rust` or `cycle`. The first bot comment links to the revision before the fix. The demo branch contains the fix. Each PR also shows the direct CLI command, which needs no Python.

The baseline coverage files contain hand-written LCOV samples. The fixes include measurements from Node for JavaScript and LLVM for Rust. The Go example uses a deliberately low warning limit to demonstrate a passing check. The TypeScript import cycle affects only the context report.

All six examples run without `--diff` or `--ratchet` and keep their current decisions. The `cr010_` cases in `tests/git.rs` replay them and compare a fresh checkout, given an explicit merge-base SHA, with the local working tree.

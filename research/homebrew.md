# CR-019 local Homebrew test

The [CRAPy v0.2.1 formula](../packaging/homebrew/crapy.rb) is **ready** for publication review. All 11 steps met their expectations on an arm64 Mac running macOS 27.2.1 build 26B131 and Homebrew 7.0.21 on 2026-12-21. The install test covered only this Mac.

Homebrew found no existing CRAPy installation. In a temporary local tap, the test replaced the expected SHA-256 with 64 zeros. Homebrew rejected the download for a checksum mismatch and left no `crapy` executable in its bin directory.

With the original formula restored, `brew install` succeeded. The cached archive matched the entry for `crapy-v0.2.1-aarch64-apple-darwin.tar.gz` in the release's `SHA256SUMS`. Both `crapy` and `cargo-crapy` reported version 0.2.1, and `brew test` passed.

CRAPy flagged identical branches in `shipping.ts` and returned `review` with exit code 1. It returned `continue` with exit code 0 for `shipping-fixed.ts`. After `brew uninstall`, neither executable remained in `/opt/homebrew/bin`.

Run `python3 -I tests/acceptance/cr019.py -v` from the repository root to verify the [capture](homebrew.json) and recompute the decision offline.

We published no tap. Publishing one is the next step and requires separate approval. The README and installation guides will omit Homebrew instructions until the tap is public.

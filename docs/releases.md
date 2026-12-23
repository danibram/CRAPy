# Install CRAPy from a release

Choose your platform on the [releases page](https://github.com/danibram/CRAPy/releases). Each archive contains `crapy`, `cargo-crapy` and the MIT license. The prebuilt executables run without Rust. You can run `cargo-crapy` directly. The `cargo crapy` spelling requires Cargo. The executables have no publisher signature. The SHA-256 checks below compare the download with the checksum file from the same release.

## Cargo

Install the [published crate](https://crates.io/crates/crapy) with `cargo install crapy --locked`. It includes `crapy` and the adjacent `cargo-crapy` executable. Keep them together on your path. Both `crapy src` and `cargo crapy src` scan the same files. Building requires Rust 1.94 or later and C/C++ compilers.

## macOS and Linux

The [Homebrew tap](https://github.com/danibram/homebrew-tap) installs both commands on macOS and Linux with glibc.

```sh
brew install danibram/tap/crapy
```

The [installer](../install.sh) uses curl, tar and the system SHA-256 utility. Linux binaries target glibc. For Alpine Linux, use the [source build](reference.md#run-it).

```sh
curl -fsSLo install-crapy.sh https://raw.githubusercontent.com/danibram/CRAPy/main/install.sh
sh install-crapy.sh
export PATH="$HOME/.local/bin:$PATH"
crapy --version
```

Add the `export` line to your shell profile for new terminals. To pin the binary version and choose a different installation directory, run `CRAPY_BIN_DIR="$HOME/bin" sh install-crapy.sh v1.0.0`. The installer replaces any existing `crapy` in the selected directory. For CI, pin the installer URL to a reviewed commit as well.

For a manual check, download the matching archive and `SHA256SUMS` from the same release. Compare the digest printed by `shasum -a 256 <archive>` on macOS or `sha256sum <archive>` on Linux with the entry for that filename.

## Windows x64

Run this in PowerShell. It verifies the archive, installs both executables in your user directory and updates the current session's path.

```powershell
$ErrorActionPreference = 'Stop'
$version = 'v1.0.0'
$file = "crapy-$version-x86_64-pc-windows-msvc.zip"
$url = "https://github.com/danibram/CRAPy/releases/download/$version"
$dir = Join-Path $env:LOCALAPPDATA 'CRAPy'
New-Item -ItemType Directory -Force $dir | Out-Null
$zip = Join-Path $dir $file
Invoke-WebRequest "$url/$file" -OutFile $zip
$manifest = Join-Path $dir 'SHA256SUMS'
Invoke-WebRequest "$url/SHA256SUMS" -OutFile $manifest
$sums = Get-Content $manifest
$entries = @($sums | Where-Object { $_.Trim().EndsWith("  $file") })
if ($entries.Count -ne 1) { throw 'Missing or duplicate checksum' }
$expected = $entries[0] -split '\s+'
if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $expected[0]) { throw 'Checksum mismatch' }
Expand-Archive $zip -DestinationPath $dir -Force
$env:Path = "$dir;$env:Path"
crapy --version
```

Add the installation directory to your user `Path` for future sessions.

## Go back to an earlier version

To return to 0.2.1, use the same method you used to install CRAPy.

- On macOS or Linux, run `sh install-crapy.sh v0.2.1` with the [installer](#macos-and-linux). It replaces both `crapy` and `cargo-crapy` in `$HOME/.local/bin` by default. If you set `CRAPY_BIN_DIR` before, use the same directory again.
- With Cargo, run `cargo install crapy --locked --version 0.2.1 --force`.
- On Windows, repeat the [PowerShell block](#windows-x64) with `$version = 'v0.2.1'`.

Run `crapy --version` and `cargo-crapy --version` to check that both report 0.2.1.

Before scanning, remove `code_lines_min_cognitive` and `hints` from your policy file. CRAPy 0.2.1 rejects either key as an unknown field and reports `unverified` with exit 2. Both [`examples/strict.toml`](../examples/strict.toml) and [`examples/policy.toml`](../examples/policy.toml) set `code_lines_min_cognitive`.

Check each `[warn]` value against the [earlier limits](migration.md#keep-the-earlier-crapy-limits). A warning that works with the 1.0 defaults can fail in 0.2.1 because each warning must fall strictly below its blocking limit. For example, 0.2.1 defaults to a cognitive limit of 15, so lower `cognitive = 15` under `[warn]` to 14 or remove that warning.

## Publish a version

The [release workflow](../.github/workflows/release.yml) reads the version from `Cargo.toml`. Update the version, lockfile, examples and action references together. Then run `cargo build --locked --release` followed by `python3 benchmark/run.py` to regenerate the benchmark results. Check that only `analyzer.version` changed in `benchmark/results.json` and that `benchmark/results.md` is unchanged.

1. Open [Actions → Release](https://github.com/danibram/CRAPy/actions/workflows/release.yml) on any branch and leave `check_only` selected. The rehearsal builds, tests and packages the CLI on all five platforms. It checks the packaged crate and skips both publishing jobs. On `main` it also verifies trusted publishing.
2. To publish, run the workflow on `main` with `check_only` cleared, or push a `vMAJOR.MINOR.PATCH` tag that matches `Cargo.toml`. Use one trigger per release.
3. Check the [crate](https://crates.io/crates/crapy) and the [GitHub assets](https://github.com/danibram/CRAPy/releases). Verify both commands using a fresh install.
4. Once GitHub publishes the archives and `SHA256SUMS`, update the version and archive URLs in `packaging/homebrew/crapy.rb`. Copy each archive's new checksum from `SHA256SUMS` into its `sha256` entry. Run `python3 -I tests/acceptance/homebrew.py` to check the formula.

On each platform, the workflow runs the packaged executables and tests the shell installer or PowerShell instructions with local fixtures. It saves the archive and installation log as separate workflow artifacts. During a release, only the Linux x86_64 runner runs the rest of the CLI test suite.

To publish the crate after the builds and package tests pass, GitHub exchanges its identity for a temporary publishing credential through the [official Rust action](https://github.com/rust-lang/crates-io-auth-action). The [trusted publisher](https://crates.io/crates/crapy/settings) must match `danibram/CRAPy`, `release.yml` and the `crates-io` environment. No long-lived Cargo token is stored in the repository.

After publishing to crates.io, the workflow uploads the binaries and `SHA256SUMS` to GitHub Releases. If that last job fails, rerun only the failed jobs.

A version published to crates.io cannot be overwritten or deleted. If the release has a bug, publish a fix under a new version number. `cargo yank` keeps Cargo from selecting the faulty version for new projects. Existing lockfiles can still use it.

Workflows that use the [GitHub Action](action.md) pin a separate tag such as `action-v1.2.0`. Publishing the CLI leaves that tag in place. Update the Action tag separately.

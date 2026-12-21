# Install CRAPy from a release

Choose your platform on the [releases page](https://github.com/danibram/CRAPy/releases). Each archive contains `crapy`, `cargo-crapy` and the MIT license. The prebuilt executables run without Rust. You can run `cargo-crapy` directly. The `cargo crapy` spelling requires Cargo. The executables have no publisher signature. The SHA-256 checks below compare the download with the checksum file from the same release.

## Cargo

Install the [published crate](https://crates.io/crates/crapy) with `cargo install crapy --locked`. It includes `crapy` and the adjacent `cargo-crapy` executable. Keep them together on your path. Both `crapy src` and `cargo crapy src` scan the same files. Building requires Rust 1.94 or later and C/C++ compilers.

## macOS and Linux

The [installer](../install.sh) uses curl, tar and the system SHA-256 utility. Linux binaries target glibc. For Alpine Linux, use the [source build](reference.md#run-it).

```sh
curl -fsSLo install-crapy.sh https://raw.githubusercontent.com/danibram/CRAPy/main/install.sh
sh install-crapy.sh
export PATH="$HOME/.local/bin:$PATH"
crapy --version
```

Add the `export` line to your shell profile for new terminals. To pin the binary version and choose a different installation directory, run `CRAPY_BIN_DIR="$HOME/bin" sh install-crapy.sh v0.2.1`. The installer replaces any existing `crapy` in the selected directory. For CI, pin the installer URL to a reviewed commit as well.

For a manual check, download the matching archive and `SHA256SUMS` from the same release. Compare the digest printed by `shasum -a 256 <archive>` on macOS or `sha256sum <archive>` on Linux with the entry for that filename.

## Windows x64

Run this in PowerShell. It verifies the archive, installs both executables in your user directory and updates the current session's path.

```powershell
$ErrorActionPreference = 'Stop'
$version = 'v0.2.1'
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

## Publish a version

The [release workflow](../.github/workflows/release.yml) reads the version from `Cargo.toml`. Update the version, lockfile, examples and action references together.

1. Open [Actions → Release](https://github.com/danibram/CRAPy/actions/workflows/release.yml) on `main`. Leave `check_only` selected to test the packaged crate and verify trusted publishing without uploading a release.
2. To publish, run it again with `check_only` cleared, or push a matching `vMAJOR.MINOR.PATCH` tag. Use one trigger per release.
3. Check the [crate](https://crates.io/crates/crapy) and the [GitHub assets](https://github.com/danibram/CRAPy/releases). Verify both commands using a fresh install.

The workflow builds five native archives and runs the packaged executables on each platform. It also tests the shell installer or the PowerShell instructions with local fixtures and saves an installation log for each platform as a separate workflow artifact. After the builds and package tests pass, GitHub exchanges its identity for a temporary publishing credential through the [official Rust action](https://github.com/rust-lang/crates-io-auth-action). The [trusted publisher](https://crates.io/crates/crapy/settings) must match `danibram/CRAPy`, `release.yml` and the `crates-io` environment. No long-lived Cargo token is stored in the repository.

After publishing to crates.io, the workflow uploads the binaries and `SHA256SUMS` to GitHub Releases. If that last job fails, rerun only the failed jobs. Cargo versions cannot be overwritten.

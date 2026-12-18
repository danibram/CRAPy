# Install CRAPy from a release

Choose your platform on the [releases page](https://github.com/danibram/CRAPy/releases). Each archive contains the CLI and the MIT license. The executables have no publisher signature. The SHA-256 checks below compare the download with the checksum file from the same release.

## macOS and Linux

The [installer](../install.sh) uses curl, tar and the system SHA-256 utility. Linux binaries target glibc. For Alpine Linux, use the [source build](../README.md#build-from-source-and-try-the-examples).

```sh
curl -fsSLo install-crapy.sh https://raw.githubusercontent.com/danibram/CRAPy/main/install.sh
sh install-crapy.sh
export PATH="$HOME/.local/bin:$PATH"
crapy --version
```

Add the `export` line to your shell profile for new terminals. To pin the binary version and choose a different installation directory, run `CRAPY_BIN_DIR="$HOME/bin" sh install-crapy.sh v0.2.0`. The installer replaces any existing `crapy` in the selected directory. For CI, pin the installer URL to a reviewed commit as well.

For a manual check, download the matching archive and `SHA256SUMS` from the same release. Compare the digest printed by `shasum -a 256 <archive>` on macOS or `sha256sum <archive>` on Linux with the entry for that filename.

## Windows x64

Run this in PowerShell. It verifies the archive, installs the executable in your user directory and updates the current session's path.

```powershell
$ErrorActionPreference = 'Stop'
$version = 'v0.2.0'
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

The [release workflow](../.github/workflows/release.yml) uses the version in `Cargo.toml`. Update the version, lockfile and installation examples together. On GitHub, open **Actions → Release → Run workflow** on `main`. Alternatively, push a matching tag such as `v0.2.0`. Use one trigger per release.

The workflow checks the version, builds five native archives, runs the Rust test suite on Linux x64 and exercises the packaged binary on each platform. After every job passes, it publishes the archives and `SHA256SUMS` to GitHub Releases. An existing release stops the workflow.

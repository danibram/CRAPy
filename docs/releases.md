# Install CRAPy from a release

Choose your platform on the [releases page](https://github.com/danibram/CRAPy/releases). Each archive contains the CLI and the MIT license. The executables have no publisher signature. The SHA-256 checks below compare the download with the checksum file from the same release.

## macOS and Linux

The following commands use curl, tar and the SHA-256 utility supplied with macOS or most Linux distributions. Linux binaries target glibc. For Alpine Linux, use the [source build](../README.md#build-from-source-and-try-the-examples).

```sh
(
  set -eu
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64)  target=aarch64-apple-darwin ;;
    Darwin-x86_64) target=x86_64-apple-darwin ;;
    Linux-x86_64)  target=x86_64-unknown-linux-gnu ;;
    Linux-aarch64) target=aarch64-unknown-linux-gnu ;;
    *) echo "No binary for this platform" >&2; exit 1 ;;
  esac
  version=v0.2.0
  file="crapy-$version-$target.tar.gz"
  url="https://github.com/danibram/CRAPy/releases/download/$version"
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  cd "$tmp"
  curl -fsSLO "$url/$file"
  curl -fsSLO "$url/SHA256SUMS"
  awk -v file="$file" '$2 == file { print }' SHA256SUMS > selected
  test -s selected
  if [ "$(uname -s)" = Darwin ]; then
    shasum -a 256 -c selected
  else
    sha256sum -c selected
  fi
  tar -xzf "$file" crapy
  mkdir -p "$HOME/.local/bin"
  install -m 755 crapy "$HOME/.local/bin/crapy"
)
export PATH="$HOME/.local/bin:$PATH"
crapy --version
```

Add the `export` line to your shell profile to keep the command available in new terminals.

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
$sums = (Invoke-RestMethod "$url/SHA256SUMS") -split "`n"
$expected = ($sums | Where-Object { $_.Trim().EndsWith("  $file") }) -split '\s+'
if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $expected[0]) { throw 'Checksum mismatch' }
Expand-Archive $zip -DestinationPath $dir -Force
$env:Path = "$dir;$env:Path"
crapy --version
```

Add the installation directory to your user `Path` for future sessions.

## Publish a version

The [release workflow](../.github/workflows/release.yml) uses the version in `Cargo.toml`. Update the version, lockfile and installation examples together. On GitHub, open **Actions → Release → Run workflow** on `main`. Alternatively, push a matching tag such as `v0.2.0`. Use one trigger per release.

The workflow checks the version, builds five native archives, runs the Rust test suite on Linux x64 and exercises the packaged binary on each platform. After every job passes, it publishes the archives and `SHA256SUMS` to GitHub Releases. An existing release stops the workflow.

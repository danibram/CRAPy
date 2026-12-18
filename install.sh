#!/bin/sh
set -eu

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64)  target=aarch64-apple-darwin ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  Linux-x86_64)  target=x86_64-unknown-linux-gnu ;;
  Linux-aarch64) target=aarch64-unknown-linux-gnu ;;
  *) echo "No CRAPy binary for this platform. See the source build in the README." >&2; exit 1 ;;
esac

bin_dir=${CRAPY_BIN_DIR:-"$HOME/.local/bin"}
version=${1:-latest}
releases=https://github.com/danibram/CRAPy/releases
if [ "$version" = latest ]; then
  url="$releases/latest/download"
elif printf '%s\n' "$version" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$'; then
  url="$releases/download/$version"
else
  echo "Usage: sh install.sh [vMAJOR.MINOR.PATCH]" >&2
  exit 1
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
(
  cd "$tmp"
  curl -fsSL "$url/SHA256SUMS" -o SHA256SUMS
  if ! file=$(awk -v target="$target" '
    $2 ~ ("^crapy-v[0-9]+[.][0-9]+[.][0-9]+-" target "[.]tar[.]gz$") { print $2; matches++ }
    END { if (matches != 1) exit 1 }
  ' SHA256SUMS); then
    echo "Expected one CRAPy archive for $target" >&2
    exit 1
  fi
  if [ "$version" != latest ] && [ "$file" != "crapy-$version-$target.tar.gz" ]; then
    echo "The archive does not match $version" >&2
    exit 1
  fi
  curl -fsSL "$url/$file" -o "$file"
  awk -v file="$file" '$2 == file { print }' SHA256SUMS > selected
  if [ "$(uname -s)" = Darwin ]; then
    shasum -a 256 -c selected
  else
    sha256sum -c selected
  fi
  tar -xzf "$file" crapy
  if tar -tzf "$file" | grep -Fxq cargo-crapy; then
    tar -xzf "$file" cargo-crapy
  fi
)
mkdir -p "$bin_dir"
install -m 755 "$tmp/crapy" "$bin_dir/crapy"
if [ -f "$tmp/cargo-crapy" ]; then
  install -m 755 "$tmp/cargo-crapy" "$bin_dir/cargo-crapy"
fi
"$bin_dir/crapy" --version
printf 'Installed in %s\n' "$bin_dir"

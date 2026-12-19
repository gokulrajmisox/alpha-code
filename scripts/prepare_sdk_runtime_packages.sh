#!/usr/bin/env bash
# Populate the platform npm packages from alpha release tarballs.
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: $0 <release-assets-directory>" >&2
  exit 2
fi

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
assets="$(cd "$1" && pwd)"

prepare() {
  local package="$1" archive="$2" archived_binary="$3" installed_binary="$4"
  local package_dir="$repo_root/sdk/npm/$package"
  rm -rf "$package_dir/bin"
  mkdir -p "$package_dir/bin"
  tar -xzf "$assets/$archive" -C "$package_dir/bin"
  mv "$package_dir/bin/$archived_binary" "$package_dir/bin/$installed_binary"
  chmod +x "$package_dir/bin/$installed_binary"
}

prepare linux-x64 alpha-linux-x86_64.tar.gz alpha-linux-x86_64 alpha
prepare linux-arm64 alpha-linux-aarch64.tar.gz alpha-linux-aarch64 alpha
prepare darwin-x64 alpha-macos-x86_64.tar.gz alpha-macos-x86_64 alpha
prepare darwin-arm64 alpha-macos-aarch64.tar.gz alpha-macos-aarch64 alpha
prepare win32-x64 alpha-windows-x86_64.tar.gz alpha-windows-x86_64.exe alpha.exe
prepare win32-arm64 alpha-windows-aarch64.tar.gz alpha-windows-aarch64.exe alpha.exe

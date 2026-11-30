#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
release_root="$repo_root/release"
tauri_root="$repo_root/src-tauri"

if ! cargo tauri --version >/dev/null 2>&1; then
  echo "需要安装 Tauri CLI: cargo install tauri-cli --version '^2' --locked" >&2
  exit 1
fi

rustup target add aarch64-apple-darwin x86_64-apple-darwin
cd "$tauri_root"
cargo tauri build --bundles dmg --target universal-apple-darwin

metadata="$(cargo metadata --format-version 1 --no-deps --manifest-path "$tauri_root/Cargo.toml")"
target_directory="$(python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])' <<<"$metadata")"
dmg_dir="$target_directory/universal-apple-darwin/release/bundle/dmg"
dmg_source="$(ls -1 "$dmg_dir"/*.dmg 2>/dev/null | head -n 1 || true)"
if [[ -z "$dmg_source" ]]; then
  echo "未找到 universal DMG: $dmg_dir" >&2
  exit 1
fi

mkdir -p "$release_root"
cp "$dmg_source" "$release_root/QQFarmCodeHelper-macos-universal.dmg"
(cd "$release_root" && shasum -a 256 "QQFarmCodeHelper-macos-universal.dmg") | tee "$release_root/QQFarmCodeHelper-macos-universal.dmg.sha256"
echo "Built: $release_root/QQFarmCodeHelper-macos-universal.dmg"

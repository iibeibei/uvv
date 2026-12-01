#!/usr/bin/env bash
# 本地构建脚本（CI 请见 .github/workflows/release.yml）
#
# 默认走平台原生工具链：
#   ./build.sh
#
# Windows 上没有 MSVC Build Tools 时，可改用 GNU 工具链：
#   UVV_GNU=1 UVV_MINGW_BIN=/c/Apps/Scoop/apps/mingw/current/bin ./build.sh
set -euo pipefail
cd "$(dirname "$0")"

if [ "${UVV_GNU:-0}" = "1" ]; then
  TC="${UVV_TOOLCHAIN:-$HOME/.rustup/toolchains/stable-x86_64-pc-windows-gnu}"
  if [ ! -x "$TC/bin/rustc.exe" ]; then
    echo "缺少 GNU 工具链：rustup toolchain install stable-x86_64-pc-windows-gnu" >&2
    exit 1
  fi
  export PATH="$TC/bin:${UVV_MINGW_BIN:-}:$PATH"
  export RUSTC="$TC/bin/rustc.exe"
  export RUSTFLAGS="-C target-feature=+crt-static -C link-self-contained=no"
  cargo build --release --locked --target x86_64-pc-windows-gnu
  OUT="target/x86_64-pc-windows-gnu/release/uvv.exe"
else
  cargo build --release --locked
  OUT="target/release/uvv"
  [ -f "$OUT.exe" ] && OUT="$OUT.exe"
fi

ls -lh "$OUT"
"$OUT" --version

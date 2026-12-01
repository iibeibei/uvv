#!/bin/sh
# 安装 uvv（uv 项目终端管理器）
#
#   curl -fsSL https://raw.githubusercontent.com/iibeibei/uvv/main/install.sh | sh
#
# 国内加速：
#   curl -fsSL https://gh-proxy.com/https://raw.githubusercontent.com/iibeibei/uvv/main/install.sh | sh
#
# 可选环境变量：
#   UVV_INSTALL_DIR  安装目录（默认 ~/.local/bin）
#   UVV_NO_MIRROR=1  不走镜像，直连 GitHub
set -eu

REPO="iibeibei/uvv"
MIRROR="https://gh-proxy.com/"
BIN="uvv"

say()  { printf '\033[36m==> %s\033[0m\n' "$1"; }
ok()   { printf '\033[32m  ok  %s\033[0m\n' "$1"; }
note() { printf '\033[33m  !   %s\033[0m\n' "$1"; }
die()  { printf '\033[31m错误：%s\033[0m\n' "$1" >&2; exit 1; }

command -v curl >/dev/null 2>&1 || die "需要 curl"
command -v tar  >/dev/null 2>&1 || die "需要 tar"

os=$(uname -s 2>/dev/null || echo unknown)
arch=$(uname -m 2>/dev/null || echo unknown)

case "$os" in
  Linux)  platform="linux" ;;
  Darwin) platform="macos" ;;
  *) die "暂不支持该系统：$os（可从源码构建：cargo build --release）" ;;
esac

case "$arch" in
  x86_64|amd64)  cpu="x86_64" ;;
  arm64|aarch64) cpu="aarch64" ;;
  *) die "暂不支持该架构：$arch（可从源码构建：cargo build --release）" ;;
esac

# 目前只发布这三个组合
case "$platform-$cpu" in
  linux-x86_64|macos-x86_64|macos-aarch64) ;;
  *) die "暂无 $platform-$cpu 的预编译产物（可从源码构建：cargo build --release）" ;;
esac

asset="uvv-$platform-$cpu.tar.gz"
url="https://github.com/$REPO/releases/latest/download/$asset"

dest="${UVV_INSTALL_DIR:-$HOME/.local/bin}"
mkdir -p "$dest" || die "无法创建目录 $dest"

tmp=$(mktemp -d 2>/dev/null || mktemp -d -t uvv)
trap 'rm -rf "$tmp"' EXIT INT TERM

say "下载 $asset"
if [ "${UVV_NO_MIRROR:-0}" = "1" ]; then
  sources="$url"
else
  sources="$MIRROR$url
$url"
fi

downloaded=0
printf '%s\n' "$sources" | while IFS= read -r src; do
  [ -n "$src" ] || continue
  case "$src" in
    "$MIRROR"*) label="镜像 gh-proxy" ;;
    *)          label="源站" ;;
  esac
  printf '    尝试 %s ...\n' "$label"
  if curl -fsSL --max-time 180 -o "$tmp/pkg.tar.gz" "$src"; then
    printf '\033[32m  ok  %s\033[0m\n' "$label"
    : > "$tmp/ok"
    break
  fi
  printf '\033[33m  !   %s 失败\033[0m\n' "$label"
done

[ -f "$tmp/ok" ] || die "下载失败。请检查网络或代理，或从 https://github.com/$REPO/releases 手动下载 $asset"

say "解压"
tar -xzf "$tmp/pkg.tar.gz" -C "$tmp" || die "解压失败"
[ -f "$tmp/$BIN" ] || die "包内未找到 $BIN"

install -m 755 "$tmp/$BIN" "$dest/$BIN" 2>/dev/null || {
  cp "$tmp/$BIN" "$dest/$BIN" && chmod 755 "$dest/$BIN"
}
ok "$dest/$BIN"

say "验证"
"$dest/$BIN" --version

case ":$PATH:" in
  *":$dest:"*)
    ok "PATH 已包含 $dest"
    ;;
  *)
    printf '\n把下面一行加入 ~/.bashrc 或 ~/.zshrc：\n'
    printf '  export PATH="%s:$PATH"\n' "$dest"
    ;;
esac

printf '\n安装完成。仓库：https://github.com/%s\n' "$REPO"

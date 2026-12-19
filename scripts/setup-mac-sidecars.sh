#!/usr/bin/env bash
# 为 macOS 开发/打包环境自动初始化 extraResources/darwin/<arch>/ 下的 ffmpeg 与 ffprobe。
# 用法：
#   bash scripts/setup-mac-sidecars.sh          # 默认安装本机架构
#   bash scripts/setup-mac-sidecars.sh arm64    # 安装 Apple Silicon (arm64)
#   bash scripts/setup-mac-sidecars.sh x64      # 安装 Intel (x64)
#   bash scripts/setup-mac-sidecars.sh all      # 同时安装 arm64 和 x64 两套
set -euo pipefail
cd "$(dirname "$0")/.."

TARGET_ARG="${1:-$(uname -m)}"

setup_arch() {
  local ARCH="$1"
  local DEST="extraResources/darwin/$ARCH"
  mkdir -p "$DEST"
  echo "============================================================"
  echo "[setup-mac-sidecars] 开始准备 darwin/$ARCH ..."
  echo "============================================================"

  local ARCH_PAT="arm64"
  [[ "$ARCH" == "x64" ]] && ARCH_PAT="x86_64"

  for BIN in ffmpeg ffprobe; do
    local TARGET_BIN="$DEST/$BIN"
    [[ -L "$TARGET_BIN" ]] && rm -f "$TARGET_BIN"
    if [[ -x "$TARGET_BIN" && ! -L "$TARGET_BIN" ]] && file -b "$TARGET_BIN" | grep -q "$ARCH_PAT"; then
      echo "  $BIN ($ARCH) 已存在且架构正确，跳过"
      continue
    fi

    echo "  从 GitHub 下载预编译静态 $BIN ($ARCH) ..."
    local URL="https://github.com/eugeneware/ffmpeg-static/releases/latest/download/${BIN}-darwin-${ARCH}.gz"
    curl -fSL "$URL" -o "${TARGET_BIN}.gz"
    gzip -d -f "${TARGET_BIN}.gz"
    chmod +x "$TARGET_BIN"
    xattr -d com.apple.quarantine "$TARGET_BIN" 2>/dev/null || true
    echo "  完成: $BIN ($ARCH)"
  done

  echo ""
  echo "[setup-mac-sidecars] $ARCH 完成！文件列表："
  ls -lh "$DEST"
  echo ""
}

case "$TARGET_ARG" in
  arm64|aarch64) setup_arch "arm64" ;;
  x64|x86_64)    setup_arch "x64" ;;
  all)
    setup_arch "arm64"
    setup_arch "x64"
    ;;
  *)
    echo "用法: $0 [arm64|x64|all]"
    exit 1
    ;;
esac

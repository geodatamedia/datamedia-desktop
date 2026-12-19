#!/usr/bin/env bash
# macOS beforeBundleCommand：Tauri 只签主程序，不自动签 resources 里的 Mach-O。
# 在打包前为 staged 的 ffmpeg / ffprobe 去符号并按需签名，以兼容 macOS 公证。
#
# 环境变量：APPLE_SIGNING_IDENTITY（未设置则跳过签名）
#           TAURI_ENV_ARCH / DATAMEDIA_MAC_ARCH
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ "$(uname)" != "Darwin" ]]; then
  echo "[macos-sign-resources] not macOS, skip"; exit 0
fi

RAW_ARCH="${DATAMEDIA_MAC_ARCH:-${TAURI_ENV_ARCH:-$(uname -m)}}"
case "$RAW_ARCH" in
  aarch64|arm64) ARCH=arm64 ;;
  x86_64|x64) ARCH=x64 ;;
  *) echo "[macos-sign-resources] unsupported arch $RAW_ARCH"; exit 1 ;;
esac

DIR="build/bundle-resources/active/darwin/$ARCH"
if [[ ! -d "$DIR" ]]; then
  echo "[macos-sign-resources] $DIR missing"; exit 1
fi

chmod +x "$DIR"/ffmpeg "$DIR"/ffprobe 2>/dev/null || true
for f in "$DIR"/ffmpeg "$DIR"/ffprobe; do
  [[ -f "$f" ]] || continue
  file -b "$f" | grep -q 'Mach-O' || continue
  if file -b "$f" | grep -q 'executable'; then
    strip "$f" 2>/dev/null || true
  else
    strip -x "$f" 2>/dev/null || true
  fi
done

if [[ -z "${APPLE_SIGNING_IDENTITY:-}" ]]; then
  echo "[macos-sign-resources] APPLE_SIGNING_IDENTITY not set, skip signing (unsigned build)"; exit 0
fi

ENT="src-tauri/macos/entitlements.plist"
count=0
for f in "$DIR"/ffmpeg "$DIR"/ffprobe; do
  if [[ -f "$f" ]] && file -b "$f" | grep -q 'Mach-O'; then
    codesign --force --timestamp --options runtime --entitlements "$ENT" --sign "$APPLE_SIGNING_IDENTITY" "$f"
    count=$((count + 1))
  fi
done
echo "[macos-sign-resources] signed $count Mach-O files in $DIR"

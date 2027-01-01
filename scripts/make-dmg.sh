#!/usr/bin/env bash
# 用 hdiutil 打 .dmg（带 Applications 快捷方式），避免 Tauri 自带 AppleScript 脚本在无界面环境超时。
# 用法: bash scripts/make-dmg.sh [arm64|x64]
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$(pwd)"
ARCH="${1:-arm64}"
case "$ARCH" in
  arm64|aarch64) ARCH=arm64; TARGET=aarch64-apple-darwin ;;
  x64|x86_64) ARCH=x64; TARGET=x86_64-apple-darwin ;;
  *) echo "用法: $0 [arm64|x64]" >&2; exit 1 ;;
esac

TARGET_ROOT="${CARGO_TARGET_DIR:-$ROOT/target}"
BUNDLE="$TARGET_ROOT/$TARGET/release/bundle"
APP="$(ls -d "$BUNDLE"/macos/*.app 2>/dev/null | head -1)"
[[ -d "${APP:-}" ]] || { echo "[make-dmg] 未找到 .app: $BUNDLE/macos" >&2; exit 1; }

NAME="$(basename "$APP" .app)"
VERSION="$(node -p "require('./package.json').version")"
mkdir -p "$BUNDLE/dmg"
DMG="$BUNDLE/dmg/${NAME}_${VERSION}_macos-${ARCH}.dmg"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
ditto "$APP" "$STAGE/$NAME.app"
# 未配置 Apple Developer ID 正式证书时，对整个 .app（含内置 ffmpeg/ffprobe）补做一次 ad-hoc 签名，
# 确保 Apple Silicon 机型在移除隔离属性（xattr -cr）后能够正常校验启动。
if [[ -z "${APPLE_SIGNING_IDENTITY:-}" ]] && command -v codesign >/dev/null 2>&1; then
  codesign --force --deep --sign - "$STAGE/$NAME.app"
fi
ln -s /Applications "$STAGE/Applications"
rm -f "$DMG"
hdiutil create -volname "$NAME" -srcfolder "$STAGE" -ov -format ULMO "$DMG" >/dev/null
echo "[make-dmg] $DMG" >&2
echo "$DMG"

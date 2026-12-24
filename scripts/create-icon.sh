#!/bin/bash

# 为 macOS .app 生成应用图标（任务 6.7）
# 使用方法: bash scripts/create-icon.sh [output-icns-path]
# 缺省输出到 <repo>/assets/AppIcon.icns；由 create-app-bundle.sh 在图标缺失时调用。
# 仅在 macOS（sips + iconutil 可用）时生成，其他平台跳过且不使打包失败。

set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(dirname "$SCRIPT_DIR")"
ICON_FILE="${1:-$PROJECT_ROOT/assets/AppIcon.icns}"

if ! command -v sips > /dev/null 2>&1 || ! command -v iconutil > /dev/null 2>&1; then
    echo "警告: sips/iconutil 不可用，跳过图标生成（.app 仍可正常打包）"
    exit 0
fi

mkdir -p "$(dirname "$ICON_FILE")"

echo "正在创建应用图标: $ICON_FILE"

TEMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TEMP_DIR"' EXIT
ICONSET_DIR="$TEMP_DIR/AppIcon.iconset"
mkdir -p "$ICONSET_DIR"

# 用 macOS 系统通用应用图标生成纯色底图，再缩放为 iconset 所需尺寸
BASE_PNG="$TEMP_DIR/base.png"
sips -s format png --out "$BASE_PNG" -s dpiHeight 72 -s dpiWidth 72 -z 1024 1024 \
    /System/Library/CoreServices/CoreTypes.bundle/Contents/Resources/GenericApplicationIcon.icns \
    > /dev/null 2>&1 || true

if [ -f "$BASE_PNG" ]; then
    sips -z 16 16 "$BASE_PNG" --out "$ICONSET_DIR/icon_16x16.png" > /dev/null
    sips -z 32 32 "$BASE_PNG" --out "$ICONSET_DIR/icon_16x16@2x.png" > /dev/null
    sips -z 32 32 "$BASE_PNG" --out "$ICONSET_DIR/icon_32x32.png" > /dev/null
    sips -z 64 64 "$BASE_PNG" --out "$ICONSET_DIR/icon_32x32@2x.png" > /dev/null
    sips -z 128 128 "$BASE_PNG" --out "$ICONSET_DIR/icon_128x128.png" > /dev/null
    sips -z 256 256 "$BASE_PNG" --out "$ICONSET_DIR/icon_128x128@2x.png" > /dev/null
    sips -z 256 256 "$BASE_PNG" --out "$ICONSET_DIR/icon_256x256.png" > /dev/null
    sips -z 512 512 "$BASE_PNG" --out "$ICONSET_DIR/icon_256x256@2x.png" > /dev/null
    sips -z 512 512 "$BASE_PNG" --out "$ICONSET_DIR/icon_512x512.png" > /dev/null
    sips -z 1024 1024 "$BASE_PNG" --out "$ICONSET_DIR/icon_512x512@2x.png" > /dev/null
else
    echo "警告: 无法生成底图，尝试用空 iconset 生成默认图标"
    for size in 16 32 128 256 512; do
        touch "$ICONSET_DIR/icon_${size}x${size}.png"
        touch "$ICONSET_DIR/icon_${size}x${size}@2x.png"
    done
fi

if iconutil -c icns "$ICONSET_DIR" -o "$ICON_FILE"; then
    echo "图标已创建: $ICON_FILE"
else
    echo "警告: iconutil 生成图标失败，.app 将不含图标文件"
fi

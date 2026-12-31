#!/bin/bash
# SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
# Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
# Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
# See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
# 创建 macOS .app 包（任务 6.7）
# 使用方法: bash scripts/create-app-bundle.sh <release-dir> <app-name> <output-dir>
# 例如: bash scripts/create-app-bundle.sh target/aarch64-apple-darwin/release "深蓝词库转换" dist/app
#
# <release-dir> 需含 imewlconverter-gui；在 <output-dir> 下生成 <app-name>.app。
#
# 环境变量:
#   IMEWL_VERSION  必需，构建版本（由 package.sh 从 cargo build script 输出取得，
#                  与 build/version.rs 注入二进制的版本同源，本脚本不计算版本）
#   IMEWL_APP_ICON 可选，.icns 图标路径；缺省为 <repo>/assets/AppIcon.icns（每次由 assets/logo.png 重新生成）
#   MACOSX_DEPLOYMENT_TARGET 可选，编译部署目标版本，同时写入 LSMinimumSystemVersion
#                  （未设置时按主机架构默认：arm64 11.0，其余 10.15；arm64 系统最低即 macOS 11）
#
# Info.plist 的 CFBundleVersion / CFBundleShortVersionString 由 IMEWL_VERSION 的数值核心
# 生成（补零到 4 段 / 3 段），与 build/version.rs 的 assembly_version()/short_version() 一致。

set -e

usage() {
    echo "使用方法: $0 <release-dir> <app-name> <output-dir>"
    echo "例如: $0 target/aarch64-apple-darwin/release \"深蓝词库转换\" dist/app"
    exit 1
}

[ "$#" -eq 3 ] || usage

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(dirname "$SCRIPT_DIR")"
RELEASE_DIR="$(cd "$1" && pwd)"
APP_NAME="$2"
OUTPUT_DIR="$(mkdir -p "$3" && cd "$3" && pwd)"

if [ -z "${IMEWL_VERSION:-}" ]; then
    echo "错误: 未设置 IMEWL_VERSION（由 package.sh 传入构建版本）"
    exit 1
fi

GUI="$RELEASE_DIR/imewlconverter-gui"
if [ ! -f "$GUI" ]; then
    echo "错误: GUI 可执行文件不存在: $GUI"
    exit 1
fi

# 取版本数值核心（去掉 -prerelease / -dev 后缀）并补零到指定段数，
# 规则与 build/version.rs 的 numeric_version() 一致，不引入独立版本算法。
numeric_version() {
    local segments="$1"
    local core="${IMEWL_VERSION%%-*}"
    local -a parts
    local out="" part i
    IFS='.' read -r -a parts <<< "$core"
    for ((i = 0; i < segments; i++)); do
        part="${parts[$i]:-0}"
        [ -n "$part" ] || part="0"
        if [ -n "$out" ]; then
            out="$out.$part"
        else
            out="$part"
        fi
    done
    printf '%s' "$out"
}

BUNDLE_VERSION="$(numeric_version 4)"
SHORT_VERSION="$(numeric_version 3)"

if [ -n "${MACOSX_DEPLOYMENT_TARGET:-}" ]; then
    MIN_SYSTEM_VERSION="$MACOSX_DEPLOYMENT_TARGET"
elif [ "$(uname -m)" = "arm64" ]; then
    MIN_SYSTEM_VERSION="11.0"
else
    MIN_SYSTEM_VERSION="10.15"
fi

APP_BUNDLE="$OUTPUT_DIR/$APP_NAME.app"
CONTENTS_DIR="$APP_BUNDLE/Contents"
MACOS_DIR="$CONTENTS_DIR/MacOS"
RESOURCES_DIR="$CONTENTS_DIR/Resources"

echo "正在创建 .app 包: $APP_BUNDLE (版本 $BUNDLE_VERSION / $SHORT_VERSION)"

rm -rf "$APP_BUNDLE"
mkdir -p "$MACOS_DIR" "$RESOURCES_DIR"
cp "$GUI" "$MACOS_DIR/imewlconverter-gui"
chmod +x "$MACOS_DIR/imewlconverter-gui"
printf 'APPL????' > "$CONTENTS_DIR/PkgInfo"

# GPLNC-1.0 分发义务：LICENSE/NOTICE/第三方声明随 .app 放进 Contents/Resources
for legal in LICENSE NOTICE THIRD_PARTY_NOTICES.md; do
    if [ ! -f "$PROJECT_ROOT/$legal" ]; then
        echo "错误: 缺少法律文件 $PROJECT_ROOT/$legal"
        exit 1
    fi
    cp "$PROJECT_ROOT/$legal" "$RESOURCES_DIR/$legal"
done

# 图标：默认每次由 assets/logo.png 重新生成，避免旧 assets/AppIcon.icns 缓存残留旧图标；
# 显式指定 IMEWL_APP_ICON 时优先使用该文件，仅在缺失时尝试调用 create-icon.sh（仅 macOS 有 sips/iconutil）。
ICON_FILE="${IMEWL_APP_ICON:-$PROJECT_ROOT/assets/AppIcon.icns}"
if [ -z "${IMEWL_APP_ICON:-}" ]; then
    rm -f "$ICON_FILE"
    bash "$SCRIPT_DIR/create-icon.sh" "$ICON_FILE"
elif [ ! -f "$ICON_FILE" ]; then
    bash "$SCRIPT_DIR/create-icon.sh" "$ICON_FILE"
fi
ICON_PLIST=""
if [ -f "$ICON_FILE" ]; then
    cp "$ICON_FILE" "$RESOURCES_DIR/AppIcon.icns"
    ICON_PLIST="    <key>CFBundleIconFile</key>
    <string>AppIcon.icns</string>
"
else
    echo "警告: 未找到应用图标，生成的 .app 不含图标文件"
fi

cat > "$CONTENTS_DIR/Info.plist" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>$APP_NAME</string>
    <key>CFBundleDisplayName</key>
    <string>$APP_NAME</string>
    <key>CFBundleIdentifier</key>
    <string>com.imewlconverter.mac</string>
    <key>CFBundleVersion</key>
    <string>$BUNDLE_VERSION</string>
    <key>CFBundleShortVersionString</key>
    <string>$SHORT_VERSION</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleExecutable</key>
    <string>imewlconverter-gui</string>
${ICON_PLIST}    <key>LSMinimumSystemVersion</key>
    <string>$MIN_SYSTEM_VERSION</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF

echo "成功创建 macOS 应用包: $APP_BUNDLE"

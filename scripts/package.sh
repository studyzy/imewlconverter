#!/bin/bash

# 跨平台发布产物打包统一入口（任务 6.7）
# 使用方法: bash scripts/package.sh <target-triple> <cargo-target-dir>/release <dist-dir>
# 例如: bash scripts/package.sh x86_64-unknown-linux-gnu target/x86_64-unknown-linux-gnu/release dist
#
# 三平台由 Release workflow（任务 7.3）统一按上述入口调用，产物全部输出到 <dist-dir>，
# workflow 用 dist/* 上传且不硬编码产物名。
#
# 版本来源（与二进制同源，本脚本不计算版本）：
#   1. 环境变量 IMEWL_VERSION（显式指定时优先）；
#   2. 否则读取 cargo build script 输出 <release-dir>/build/*/output 中的
#      cargo:rustc-env=IMEWL_VERSION=...，即 build/version.rs 注入二进制的值。
#
# 产物：
#   *-pc-windows-*    imewlconverter-<version>-<target>.zip
#                     （imewlconverter.exe + imewlconverter-gui.exe）
#   *-unknown-linux-* imewlconverter-<version>-<target>.tar.gz
#                     （imewlconverter + imewlconverter-gui）
#   *-apple-darwin    imewlconverter-<version>-<target>-cli.tar.gz（imewlconverter）
#                     imewlconverter-gui-<version>-<target>.zip（<app-name>.app）

set -e

usage() {
    echo "使用方法: $0 <target-triple> <cargo-target-dir>/release <dist-dir>"
    echo "例如: $0 x86_64-unknown-linux-gnu target/x86_64-unknown-linux-gnu/release dist"
    exit 1
}

[ "$#" -eq 3 ] || usage

TARGET="$1"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RELEASE_DIR="$(cd "$2" && pwd)"
DIST_DIR="$(mkdir -p "$3" && cd "$3" && pwd)"

resolve_version() {
    if [ -n "${IMEWL_VERSION:-}" ]; then
        printf '%s' "$IMEWL_VERSION"
        return
    fi
    local output version
    for output in "$RELEASE_DIR"/build/*/output; do
        [ -f "$output" ] || continue
        version="$(sed -n 's/^cargo:rustc-env=IMEWL_VERSION=//p' "$output" | head -n 1)"
        if [ -n "$version" ]; then
            printf '%s' "$version"
            return
        fi
    done
}

require_file() {
    if [ ! -f "$1" ]; then
        echo "错误: 构建产物不存在: $1"
        exit 1
    fi
}

require_cmd() {
    if ! command -v "$1" > /dev/null 2>&1; then
        echo "错误: 打包需要命令 '$1'，请先安装"
        exit 1
    fi
}

VERSION="$(resolve_version)"
if [ -z "$VERSION" ]; then
    echo "错误: 无法确定构建版本。请设置 IMEWL_VERSION，或传入含 cargo build/*/output 的 release 目录"
    exit 1
fi

echo "打包目标: $TARGET"
echo "构建版本: $VERSION（来源: IMEWL_VERSION / cargo build script 输出）"

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
ARCHIVES=()

case "$TARGET" in
    *-pc-windows-*)
        require_cmd zip
        CLI="imewlconverter.exe"
        GUI="imewlconverter-gui.exe"
        require_file "$RELEASE_DIR/$CLI"
        require_file "$RELEASE_DIR/$GUI"
        mkdir -p "$STAGE/bin"
        cp "$RELEASE_DIR/$CLI" "$RELEASE_DIR/$GUI" "$STAGE/bin/"
        ARCHIVE="$DIST_DIR/imewlconverter-$VERSION-$TARGET.zip"
        (cd "$STAGE/bin" && zip -q -r "$ARCHIVE" "$CLI" "$GUI")
        ARCHIVES+=("$ARCHIVE")
        ;;
    *-unknown-linux-*)
        require_cmd tar
        CLI="imewlconverter"
        GUI="imewlconverter-gui"
        require_file "$RELEASE_DIR/$CLI"
        require_file "$RELEASE_DIR/$GUI"
        mkdir -p "$STAGE/bin"
        cp "$RELEASE_DIR/$CLI" "$RELEASE_DIR/$GUI" "$STAGE/bin/"
        chmod +x "$STAGE/bin/$CLI" "$STAGE/bin/$GUI"
        ARCHIVE="$DIST_DIR/imewlconverter-$VERSION-$TARGET.tar.gz"
        tar -czf "$ARCHIVE" -C "$STAGE/bin" "$CLI" "$GUI"
        ARCHIVES+=("$ARCHIVE")
        ;;
    *-apple-darwin)
        require_cmd tar
        require_cmd zip
        CLI="imewlconverter"
        GUI="imewlconverter-gui"
        APP_NAME="深蓝词库转换"
        require_file "$RELEASE_DIR/$CLI"
        mkdir -p "$STAGE/bin" "$STAGE/app"
        cp "$RELEASE_DIR/$CLI" "$STAGE/bin/"
        chmod +x "$STAGE/bin/$CLI"
        CLI_ARCHIVE="$DIST_DIR/imewlconverter-$VERSION-$TARGET-cli.tar.gz"
        tar -czf "$CLI_ARCHIVE" -C "$STAGE/bin" "$CLI"
        ARCHIVES+=("$CLI_ARCHIVE")

        IMEWL_VERSION="$VERSION" bash "$SCRIPT_DIR/create-app-bundle.sh" \
            "$RELEASE_DIR" "$APP_NAME" "$STAGE/app"
        GUI_ARCHIVE="$DIST_DIR/imewlconverter-gui-$VERSION-$TARGET.zip"
        (cd "$STAGE/app" && zip -q -r "$GUI_ARCHIVE" "$APP_NAME.app")
        ARCHIVES+=("$GUI_ARCHIVE")
        ;;
    *)
        echo "错误: 不支持的 target: $TARGET"
        exit 1
        ;;
esac

echo "打包完成，产物清单:"
for archive in "${ARCHIVES[@]}"; do
    echo "  $archive ($(du -h "$archive" | cut -f1))"
done

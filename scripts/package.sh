#!/bin/bash
# SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
# Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
# Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
# See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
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
# 产物（每个归档根目录均包含 LICENSE、NOTICE、THIRD_PARTY_NOTICES.md）：
#   *-pc-windows-*    imewlconverter-<version>-<target>.zip
#                     （imewlconverter.exe + 深蓝词库转换.exe + 法律文件；GUI 打包时更名为中文名）
#   *-unknown-linux-* imewlconverter-<version>-<target>.tar.gz
#                     （imewlconverter + imewlconverter-gui + 法律文件）
#   *-apple-darwin    imewlconverter-<version>-<target>-cli.tar.gz（imewlconverter + 法律文件）
#                     imewlconverter-gui-<version>-<target>.zip（<app-name>.app，法律文件在 Contents/Resources）
#                     imewlconverter-gui-<version>-<target>.dmg（<app-name>.app + Applications 快捷方式，UDZO 压缩镜像）

set -e

usage() {
    echo "使用方法: $0 <target-triple> <cargo-target-dir>/release <dist-dir>"
    echo "例如: $0 x86_64-unknown-linux-gnu target/x86_64-unknown-linux-gnu/release dist"
    exit 1
}

[ "$#" -eq 3 ] || usage

TARGET="$1"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
RELEASE_DIR="$(cd "$2" && pwd)"
DIST_DIR="$(mkdir -p "$3" && cd "$3" && pwd)"

resolve_version() {
    if [ -n "${IMEWL_VERSION:-}" ]; then
        printf '%s' "$IMEWL_VERSION"
        return
    fi
    local output version
    # 旧哈希目录可能残留旧版本 output（Fresh 命中缓存时不重写），按修改时间最新优先
    for output in $(ls -t "$RELEASE_DIR"/build/*/output 2>/dev/null); do
        [ -f "$output" ] || continue
        version="$(sed -n 's/^cargo::\?rustc-env=IMEWL_VERSION=//p' "$output" | head -n 1)"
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

LEGAL_FILES=(LICENSE NOTICE THIRD_PARTY_NOTICES.md)

copy_legal_files() {
    local dest="$1" file
    for file in "${LEGAL_FILES[@]}"; do
        require_file "$PROJECT_ROOT/$file"
        cp "$PROJECT_ROOT/$file" "$dest/$file"
    done
}

verify_archive_entries() {
    local archive="$1" list_cmd="$2"; shift 2
    local entries file
    case "$list_cmd" in
        tar) entries="$(tar -tzf "$archive" | sed 's|^\./||')" ;;
        *) echo "错误: 未知归档校验方式: $list_cmd"; exit 1 ;;
    esac
    for file in "$@"; do
        if ! printf '%s\n' "$entries" | grep -Fxq "$file"; then
            echo "错误: 归档 $archive 缺少法律文件 $file"
            exit 1
        fi
    done
    echo "已校验法律文件: $(basename "$archive") 包含 LICENSE / NOTICE / THIRD_PARTY_NOTICES.md"
}

find_powershell() {
    local cand
    for cand in powershell.exe powershell pwsh; do
        if command -v "$cand" > /dev/null 2>&1; then
            printf '%s' "$cand"
            return 0
        fi
    done
    return 1
}

to_ps_path() {
    if command -v cygpath > /dev/null 2>&1; then
        cygpath -m "$1"
    else
        printf '%s' "$1"
    fi
}

ps_quote() {
    printf "'%s'" "$(printf '%s' "$1" | sed "s/'/''/g")"
}

# zip 打包：非 Windows 优先系统 zip，Windows 优先 PowerShell Compress-Archive（UTF-8 文件名标记），缺失再回退
create_zip() {
    local archive="$1" src_dir="$2"; shift 2
    # Windows（MSYS/Git Bash）统一优先 PowerShell Compress-Archive：.NET 写入 UTF-8 EFS 文件名标记，
    # 保证 zip 内中文名（深蓝词库转换.exe）在资源管理器/Expand-Archive 解压时不乱码；MSYS zip 不保证该标记。
    case "$(uname -s)" in
        MINGW*|MSYS*|CYGWIN*) ;;
        *)
            if command -v zip > /dev/null 2>&1; then
                (cd "$src_dir" && zip -q -r "$archive" "$@")
                return
            fi
            ;;
    esac
    local ps a s
    ps="$(find_powershell)" || { echo "错误: 未找到 zip 或 PowerShell，无法创建 zip"; exit 1; }
    a="$(ps_quote "$(to_ps_path "$archive")")"
    s="$(ps_quote "$(to_ps_path "$src_dir")")"
    "$ps" -NoProfile -ExecutionPolicy Bypass -Command \
        "Compress-Archive -Path (Join-Path $s '*') -DestinationPath $a -Force"
}

# zip 校验：非 Windows 优先 unzip 列表核对；Windows 或缺 unzip 时用 Expand-Archive 实际解压后核对
verify_zip_entries() {
    local archive="$1"; shift
    local file
    # Windows 走 PowerShell Expand-Archive 实际解压核对：避免 unzip -Z1 在 C locale 下转义中文条目名
    case "$(uname -s)" in
        MINGW*|MSYS*|CYGWIN*) ;;
        *)
            if command -v unzip > /dev/null 2>&1; then
                local entries
                entries="$(unzip -Z1 "$archive")"
                for file in "$@"; do
                    if ! printf '%s\n' "$entries" | grep -Fxq "$file"; then
                        echo "错误: 归档 $archive 缺少条目 $file"
                        exit 1
                    fi
                done
                echo "已校验 zip: $(basename "$archive") 包含所需文件"
                return
            fi
            ;;
    esac
    local ps a v vdir
    ps="$(find_powershell)" || { echo "错误: 未找到 unzip 或 PowerShell，无法校验 zip"; exit 1; }
    vdir="$STAGE/verify-zip-$$"
    mkdir -p "$vdir"
    a="$(ps_quote "$(to_ps_path "$archive")")"
    v="$(ps_quote "$(to_ps_path "$vdir")")"
    "$ps" -NoProfile -ExecutionPolicy Bypass -Command \
        "Expand-Archive -Path $a -DestinationPath $v -Force"
    for file in "$@"; do
        if [ ! -f "$vdir/$file" ]; then
            echo "错误: 归档 $archive 缺少条目 $file"
            exit 1
        fi
    done
    rm -rf "$vdir"
    echo "已校验 zip（Expand-Archive 解压核对）: $(basename "$archive")"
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
        CLI="imewlconverter.exe"
        GUI="imewlconverter-gui.exe"
        GUI_PKG="深蓝词库转换.exe"
        require_file "$RELEASE_DIR/$CLI"
        require_file "$RELEASE_DIR/$GUI"
        mkdir -p "$STAGE/bin"
        cp "$RELEASE_DIR/$CLI" "$STAGE/bin/$CLI"
        cp "$RELEASE_DIR/$GUI" "$STAGE/bin/$GUI_PKG"
        copy_legal_files "$STAGE/bin"
        ARCHIVE="$DIST_DIR/imewlconverter-$VERSION-$TARGET.zip"
        create_zip "$ARCHIVE" "$STAGE/bin" "$CLI" "$GUI_PKG" "${LEGAL_FILES[@]}"
        verify_zip_entries "$ARCHIVE" "$CLI" "$GUI_PKG" "${LEGAL_FILES[@]}"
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
        copy_legal_files "$STAGE/bin"
        ARCHIVE="$DIST_DIR/imewlconverter-$VERSION-$TARGET.tar.gz"
        tar -czf "$ARCHIVE" -C "$STAGE/bin" "$CLI" "$GUI" "${LEGAL_FILES[@]}"
        verify_archive_entries "$ARCHIVE" tar "${LEGAL_FILES[@]}"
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
        copy_legal_files "$STAGE/bin"
        CLI_ARCHIVE="$DIST_DIR/imewlconverter-$VERSION-$TARGET-cli.tar.gz"
        tar -czf "$CLI_ARCHIVE" -C "$STAGE/bin" "$CLI" "${LEGAL_FILES[@]}"
        verify_archive_entries "$CLI_ARCHIVE" tar "${LEGAL_FILES[@]}"
        ARCHIVES+=("$CLI_ARCHIVE")

        IMEWL_VERSION="$VERSION" bash "$SCRIPT_DIR/create-app-bundle.sh" \
            "$RELEASE_DIR" "$APP_NAME" "$STAGE/app"
        GUI_ARCHIVE="$DIST_DIR/imewlconverter-gui-$VERSION-$TARGET.zip"
        APP_LEGAL_FILES=()
        for file in "${LEGAL_FILES[@]}"; do APP_LEGAL_FILES+=("$APP_NAME.app/Contents/Resources/$file"); done
        if command -v ditto > /dev/null 2>&1; then
            # ditto 原生写入 UTF-8 文件名标记并保留 bundle 元数据；unzip -Z1 在 C locale 下会转义中文名，
            # 故校验改为解压后按文件存在性核对（同时验证 .app 二进制与 Info.plist 存在）。
            ditto -c -k --keepParent "$STAGE/app/$APP_NAME.app" "$GUI_ARCHIVE"
            UNZIP_VERIFY="$STAGE/verify-app-$$"
            mkdir -p "$UNZIP_VERIFY"
            ditto -x -k "$GUI_ARCHIVE" "$UNZIP_VERIFY"
            test -x "$UNZIP_VERIFY/$APP_NAME.app/Contents/MacOS/imewlconverter-gui"
            test -f "$UNZIP_VERIFY/$APP_NAME.app/Contents/Info.plist"
            for file in "${APP_LEGAL_FILES[@]}"; do
                if [ ! -f "$UNZIP_VERIFY/$file" ]; then
                    echo "错误: 归档 $GUI_ARCHIVE 缺少条目 $file"
                    rm -rf "$UNZIP_VERIFY"
                    exit 1
                fi
            done
            rm -rf "$UNZIP_VERIFY"
            echo "已校验 GUI zip（ditto 打包并解压核对）: $(basename "$GUI_ARCHIVE")"
        else
            create_zip "$GUI_ARCHIVE" "$STAGE/app" "$APP_NAME.app"
            verify_zip_entries "$GUI_ARCHIVE" "${APP_LEGAL_FILES[@]}"
        fi
        ARCHIVES+=("$GUI_ARCHIVE")

        # 生成 DMG（含 .app、Applications 拖放快捷方式与首次打开说明），并实际挂载核对内容
        require_cmd hdiutil
        ln -sfn /Applications "$STAGE/app/Applications"
        FIRST_OPEN_GUIDE="首次打开说明.txt"
        cat > "$STAGE/app/$FIRST_OPEN_GUIDE" <<EOF
深蓝词库转换 — macOS 首次打开说明

本应用未使用 Apple 开发者证书签名/公证，从浏览器或聊天工具下载后可能提示“无法打开”或“已损坏”。

解决方法（推荐）：
1. 将「$APP_NAME.app」拖入「应用程序」（Applications）文件夹。
2. 打开「终端」（Terminal），执行以下命令去除隔离属性并打开：

   xattr -cr "/Applications/$APP_NAME.app"
   open "/Applications/$APP_NAME.app"

如仍提示签名问题，可再执行一次 ad-hoc 重签名后打开：

   codesign --force --deep --sign - "/Applications/$APP_NAME.app"
   open "/Applications/$APP_NAME.app"

提示：xattr -cr 会清除整个应用的扩展属性（含隔离标记），请只对从本仓库官方 Release 下载的应用执行。
EOF
        DMG_ARCHIVE="$DIST_DIR/imewlconverter-gui-$VERSION-$TARGET.dmg"
        hdiutil create -volname "$APP_NAME" -srcfolder "$STAGE/app" -ov -format UDZO "$DMG_ARCHIVE"
        MOUNT_DIR="$(mktemp -d)"
        if ! hdiutil attach -nobrowse -readonly -mountpoint "$MOUNT_DIR" "$DMG_ARCHIVE" > /dev/null; then
            rmdir "$MOUNT_DIR" 2> /dev/null || true
            echo "错误: 无法挂载 DMG: $DMG_ARCHIVE"
            exit 1
        fi
        DMG_OK=1
        [ -d "$MOUNT_DIR/$APP_NAME.app" ] || DMG_OK=0
        [ -f "$MOUNT_DIR/$FIRST_OPEN_GUIDE" ] || DMG_OK=0
        for file in "${APP_LEGAL_FILES[@]}"; do
            [ -f "$MOUNT_DIR/$file" ] || DMG_OK=0
        done
        hdiutil detach "$MOUNT_DIR" -force > /dev/null 2>&1 || true
        rmdir "$MOUNT_DIR" 2> /dev/null || true
        if [ "$DMG_OK" -ne 1 ]; then
            echo "错误: DMG $DMG_ARCHIVE 缺少应用包或法律文件"
            exit 1
        fi
        echo "已校验 DMG（挂载核对）: $(basename "$DMG_ARCHIVE") 包含 $APP_NAME.app 与法律文件"
        ARCHIVES+=("$DMG_ARCHIVE")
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

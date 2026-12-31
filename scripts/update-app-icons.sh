#!/bin/bash
# SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
# Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
# Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
# See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
# 以官方应用图标主图统一生成/刷新所有平台图标资产：
#   assets/logo.png（主图，原样保留源 PNG 字节与 C2PA 来源元数据）
#   crates/imewl-gui/ui/app-icon.png（256×256，Slint 窗口/关于页/macOS Dock）
#   crates/imewl-gui/ui/app-icon.ico（16/24/32/48/64/128/256 七档 PNG 帧，Windows PE 资源）
#   assets/AppIcon.icns（macOS .app 图标，调用 create-icon.sh 生成）
# 使用方法:
#   bash scripts/update-app-icons.sh                   # 用现有 assets/logo.png 重新生成派生图标
#   bash scripts/update-app-icons.sh <source-png>      # 先更新 assets/logo.png 主图，再生成全部图标
# 需要 macOS 的 sips、iconutil 以及 python3（仅用标准库打包 ICO）。

set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(dirname "$SCRIPT_DIR")"
LOGO_FILE="$PROJECT_ROOT/assets/logo.png"
PNG_FILE="$PROJECT_ROOT/crates/imewl-gui/ui/app-icon.png"
ICO_FILE="$PROJECT_ROOT/crates/imewl-gui/ui/app-icon.ico"
SOURCE_PNG="${1:-$LOGO_FILE}"

if [ ! -f "$SOURCE_PNG" ]; then
    echo "错误: 图标源文件不存在: $SOURCE_PNG" >&2
    exit 1
fi
if ! command -v sips > /dev/null 2>&1 || ! command -v iconutil > /dev/null 2>&1; then
    echo "错误: 需要 macOS sips 与 iconutil 才能生成图标" >&2
    exit 1
fi
if ! command -v python3 > /dev/null 2>&1; then
    echo "错误: 生成 app-icon.ico 需要 python3" >&2
    exit 1
fi

TEMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TEMP_DIR"' EXIT

# 校验源 PNG 为方形 RGBA，并先写入临时目录，避免自拷贝截断源文件
python3 - "$SOURCE_PNG" "$TEMP_DIR/logo-source.png" <<'PY'
import shutil, struct, sys

src, dst = sys.argv[1], sys.argv[2]
data = open(src, "rb").read()
if data[:8] != b"\x89PNG\r\n\x1a\n" or data[12:16] != b"IHDR":
    raise SystemExit(f"错误: 不是有效 PNG 文件: {src}")
w, h = struct.unpack(">II", data[16:24])
if w != h:
    raise SystemExit(f"错误: 图标主图必须为正方形，实际 {w}x{h}")
if data[24] != 8 or data[25] != 6:
    raise SystemExit(f"错误: 图标主图必须为 8-bit RGBA PNG，实际深度 {data[24]} 颜色类型 {data[25]}")
shutil.copyfile(src, dst)
print(f"主图校验通过: {w}x{h} RGBA")
PY

mkdir -p "$TEMP_DIR/ico"
for size in 16 24 32 48 64 128 256; do
    sips -s format png -z "$size" "$size" "$TEMP_DIR/logo-source.png" \
        --out "$TEMP_DIR/ico/icon_$size.png" > /dev/null
done
sips -s format png -z 256 256 "$TEMP_DIR/logo-source.png" \
    --out "$TEMP_DIR/app-icon.png" > /dev/null

python3 - "$TEMP_DIR/app-icon.ico" "$TEMP_DIR/ico" <<'PY'
import struct, sys

out_path, ico_dir = sys.argv[1], sys.argv[2]
sizes = [16, 24, 32, 48, 64, 128, 256]
frames = []
for size in sizes:
    data = open(f"{ico_dir}/icon_{size}.png", "rb").read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise SystemExit(f"错误: 缩放帧不是有效 PNG: {size}")
    w, h = struct.unpack(">II", data[16:24])
    if (w, h) != (size, size):
        raise SystemExit(f"错误: 缩放帧尺寸不符: 期望 {size}x{size}，实际 {w}x{h}")
    frames.append((size, data))

offset = 6 + 16 * len(frames)
directory = bytearray()
payload = bytearray()
for size, data in frames:
    dim = 0 if size == 256 else size
    directory.extend(struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(data), offset))
    payload.extend(data)
    offset += len(data)

with open(out_path, "wb") as f:
    f.write(struct.pack("<HHH", 0, 1, len(frames)))
    f.write(directory)
    f.write(payload)
PY

# 全部生成成功后再替换仓库内资产
cp "$TEMP_DIR/logo-source.png" "$LOGO_FILE"
cp "$TEMP_DIR/app-icon.png" "$PNG_FILE"
cp "$TEMP_DIR/app-icon.ico" "$ICO_FILE"

bash "$SCRIPT_DIR/create-icon.sh" "$PROJECT_ROOT/assets/AppIcon.icns"

echo "应用图标已全部更新:"
echo "  $LOGO_FILE"
echo "  $PNG_FILE"
echo "  $ICO_FILE"
echo "  $PROJECT_ROOT/assets/AppIcon.icns"

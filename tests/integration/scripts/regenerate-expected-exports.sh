#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
# Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
# Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
# See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
# 重新生成2-exports测试套件的预期输出文件
# 用途：将CSV源数据导出为各种输入法格式的预期输出

set -euo pipefail

# 获取脚本所在目录
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
TEST_CASES_DIR="${REPO_ROOT}/tests/integration/test-cases/2-exports"
EXPECTED_DIR="${TEST_CASES_DIR}/expected"
SOURCE_CSV="${TEST_CASES_DIR}/source/source-data-csv.txt"
SCEL_SOURCE="${REPO_ROOT}/data/fixtures/唐诗300首【官方推荐】.scel"
ARRAY30_CODE="${REPO_ROOT}/data/fixtures/array30.txt"

# CLI 二进制路径（Rust 原生二进制；由 IMEWL_CLI 指定，默认 release 产物）
# shellcheck source=../lib/test-helpers.sh
source "${SCRIPT_DIR}/../lib/test-helpers.sh"
CLI_BIN="$(resolve_converter_cli)"

# 检查CLI工具是否存在
if [[ ! -x "${CLI_BIN}" ]]; then
    echo "错误: CLI工具不存在: ${CLI_BIN}"
    echo "请先构建项目: cargo build --release -p imewl-app（或设置 IMEWL_CLI）"
    exit 1
fi

# 检查源文件是否存在
if [[ ! -f "${SOURCE_CSV}" ]]; then
    echo "错误: CSV源文件不存在: ${SOURCE_CSV}"
    exit 1
fi

# 确保输出目录存在
mkdir -p "${EXPECTED_DIR}"

echo "========================================="
echo "重新生成2-exports测试预期输出文件"
echo "========================================="
echo "源CSV: ${SOURCE_CSV}"
echo "输出目录: ${EXPECTED_DIR}"
echo ""

# 计数器
success_count=0
fail_count=0

# E01: CSV到搜狗拼音文本
echo "生成 E01-CSV到搜狗拼音文本..."
if "${CLI_BIN}" -i self -o sgpy -O "${EXPECTED_DIR}/e01-csv-to-sgpy.expected" "${SOURCE_CSV}" 2>&1 | grep -q "转换完成"; then
    echo "  ✓ 成功"
    success_count=$((success_count + 1))
else
    echo "  ✗ 失败"
    fail_count=$((fail_count + 1))
fi

# E02: CSV到QQ拼音文本 (UTF-16LE编码)
echo "生成 E02-CSV到QQ拼音文本..."
if "${CLI_BIN}" -i self -o qqpy -O "${EXPECTED_DIR}/e02-csv-to-qqpy.expected" "${SOURCE_CSV}" 2>&1 | grep -q "转换完成"; then
    # 转换为UTF-16LE编码
    iconv -f UTF-8 -t UTF-16LE "${EXPECTED_DIR}/e02-csv-to-qqpy.expected" > "${EXPECTED_DIR}/e02-csv-to-qqpy.tmp"
    mv "${EXPECTED_DIR}/e02-csv-to-qqpy.tmp" "${EXPECTED_DIR}/e02-csv-to-qqpy.expected"
    echo "  ✓ 成功 (已转换为UTF-16LE)"
    success_count=$((success_count + 1))
else
    echo "  ✗ 失败"
    fail_count=$((fail_count + 1))
fi

# E03: CSV到Rime格式
echo "生成 E03-CSV到Rime格式..."
if "${CLI_BIN}" -i self -o rime -O "${EXPECTED_DIR}/e03-csv-to-rime.expected" "${SOURCE_CSV}" 2>&1 | grep -q "转换完成"; then
    echo "  ✓ 成功"
    success_count=$((success_count + 1))
else
    echo "  ✗ 失败"
    fail_count=$((fail_count + 1))
fi

# E04: CSV到微软拼音 (已禁用，跳过)
echo "跳过 E04-CSV到微软拼音 (已禁用)"

# E06: CSV到谷歌拼音
echo "生成 E06-CSV到谷歌拼音..."
if "${CLI_BIN}" -i self -o ggpy -O "${EXPECTED_DIR}/e06-csv-to-ggpy.expected" "${SOURCE_CSV}" 2>&1 | grep -q "转换完成"; then
    echo "  ✓ 成功"
    success_count=$((success_count + 1))
else
    echo "  ✗ 失败"
    fail_count=$((fail_count + 1))
fi

# E07: CSV到百度拼音
echo "生成 E07-CSV到百度拼音..."
if "${CLI_BIN}" -i self -o bdpy -O "${EXPECTED_DIR}/e07-csv-to-bdpy.expected" "${SOURCE_CSV}" 2>&1 | grep -q "转换完成"; then
    echo "  ✓ 成功"
    success_count=$((success_count + 1))
else
    echo "  ✗ 失败"
    fail_count=$((fail_count + 1))
fi

# E08: CSV到拼音加加
echo "生成 E08-CSV到拼音加加..."
if "${CLI_BIN}" -i self -o pyjj -O "${EXPECTED_DIR}/e08-csv-to-pyjj.expected" "${SOURCE_CSV}" 2>&1 | grep -q "转换完成"; then
    echo "  ✓ 成功"
    success_count=$((success_count + 1))
else
    echo "  ✗ 失败"
    fail_count=$((fail_count + 1))
fi

# E09: CSV到紫光拼音
echo "生成 E09-CSV到紫光拼音..."
if "${CLI_BIN}" -i self -o zgpy -O "${EXPECTED_DIR}/e09-csv-to-zgpy.expected" "${SOURCE_CSV}" 2>&1 | grep -q "转换完成"; then
    echo "  ✓ 成功"
    success_count=$((success_count + 1))
else
    echo "  ✗ 失败"
    fail_count=$((fail_count + 1))
fi

# E14: CSV到libpinyin
echo "生成 E14-CSV到libpinyin..."
if "${CLI_BIN}" -i self -o libpy -O "${EXPECTED_DIR}/e14-csv-to-libpy.expected" "${SOURCE_CSV}" 2>&1 | grep -q "转换完成"; then
    echo "  ✓ 成功"
    success_count=$((success_count + 1))
else
    echo "  ✗ 失败"
    fail_count=$((fail_count + 1))
fi

# E15: CSV到FIT输入法
echo "生成 E15-CSV到FIT输入法..."
if "${CLI_BIN}" -i self -o fit -O "${EXPECTED_DIR}/e15-csv-to-fit.expected" "${SOURCE_CSV}" 2>&1 | grep -q "转换完成"; then
    echo "  ✓ 成功"
    success_count=$((success_count + 1))
else
    echo "  ✗ 失败"
    fail_count=$((fail_count + 1))
fi

# E16: CSV到Mac简体拼音
echo "生成 E16-CSV到Mac简体拼音..."
if "${CLI_BIN}" -i self -o plist -O "${EXPECTED_DIR}/e16-csv-to-plist.expected" "${SOURCE_CSV}" 2>&1 | grep -q "转换完成"; then
    echo "  ✓ 成功"
    success_count=$((success_count + 1))
else
    echo "  ✗ 失败"
    fail_count=$((fail_count + 1))
fi

# E10-E13, E05: 往返测试 (已禁用，跳过)
echo "跳过往返测试用例 (E05, E10-E13, 已禁用)"

# E17: CSV(source-data-csv.txt, self)到行列30自定义编码(self)
echo "生成 E17-CSV到行列30自定义编码(self -> self)..."
if [[ -f "${SOURCE_CSV}" ]] && [[ -f "${ARRAY30_CODE}" ]]; then
    if "${CLI_BIN}" \
        -i self -o self -O "${EXPECTED_DIR}/e17-csv-to-array30.expected" \
        -c "${ARRAY30_CODE}" \
        -m "code_e2=p11+p12+p21+p22,code_e3=p11+p21+p31+p32,code_a4=p11+p21+p31+n11" \
        -F "213',nyyy" \
        "${SOURCE_CSV}" 2>&1 | grep -q "转换完成"; then
        echo "  ✓ 成功"
        success_count=$((success_count + 1))
    else
        echo "  ✗ 失败"
        fail_count=$((fail_count + 1))
    fi
else
    echo "  ⚠️  跳过 (源文件或编码文件不存在)"
fi

echo ""
echo "========================================="
echo "完成!"
echo "成功: ${success_count} 个"
echo "失败: ${fail_count} 个"
echo "生成的文件位于: ${EXPECTED_DIR}"
echo "========================================="

# 返回退出码
if [[ ${fail_count} -eq 0 ]]; then
    exit 0
else
    exit 1
fi

#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
# Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
# Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
# See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
# 验证 --list-formats 输出包含所有预期格式
# 修复 Issue #395: 确保命令行模式下能全量支持所有输入法格式

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../../.." && pwd)"
# 与集成测试框架一致：IMEWL_CLI 可指向任意实现，默认 host 原生 release CLI。
CLI_PATH="${IMEWL_CLI:-${REPO_ROOT}/target/release/imewlconverter}"
if [[ "${CLI_PATH}" != /* && "${CLI_PATH}" == */* ]]; then
    CLI_PATH="${REPO_ROOT}/${CLI_PATH}"
fi

# 检查 CLI 是否存在
if [[ ! -x "${CLI_PATH}" ]]; then
    echo "错误: CLI 工具不存在: ${CLI_PATH}" >&2
    echo "请先构建项目: make build-cli-release（或设置 IMEWL_CLI）" >&2
    exit 1
fi

# 运行 --list-formats
OUTPUT=$("${CLI_PATH}" --list-formats 2>&1)

# 定义所有应该存在的输入格式
EXPECTED_IMPORTS=(
    bcd bdict bdpy bdpybin bdsj bdsje bing cjpt emoji fit gboard ggpy
    ifly jd jdmb jdzm ld2 libimebin libimetxt libpy mspy plist pyim pyjj
    qcel qingjiantsv qj qpyd qqdy qqpy qqpye qqsj qqwb rime rimedb scel self sgpy
    sgpybin sspy sxpy uwl wb86 wb98 wbnewage win10mspy win10mspyss
    wanxiang win10mswb word xiaoxiao xywb yahoo zgpy
)

# 定义所有应该存在的输出格式
EXPECTED_EXPORTS=(
    bcd bdpy bdsj bdsje bing cjpt cysl dy erbi fit gboard ggpy ifly
    jd jdzm libimebin libimetxt libpy mspy plist pyim pyjj qingjiantsv qj qqdy qqpy qqpye qqsj
    qqwb rime scel self sgpy sspy sxpy wanxiang wb86 wb98 wbnewage win10mspy
    win10mspyss win10mswb word xiaoxiao xywb yahoo zgpy
)

FAILED=0

echo "验证 --list-formats 输出..."
echo ""

# 验证输入格式
echo "检查输入格式 (预期 ${#EXPECTED_IMPORTS[@]} 种):"
MISSING_IMPORTS=()
for fmt in "${EXPECTED_IMPORTS[@]}"; do
    if ! echo "${OUTPUT}" | grep -q "^  ${fmt} "; then
        MISSING_IMPORTS+=("${fmt}")
    fi
done

if [[ ${#MISSING_IMPORTS[@]} -eq 0 ]]; then
    echo "  PASS: 所有 ${#EXPECTED_IMPORTS[@]} 种输入格式均已注册"
else
    echo "  FAIL: 缺少 ${#MISSING_IMPORTS[@]} 种输入格式:"
    for fmt in "${MISSING_IMPORTS[@]}"; do
        echo "    - ${fmt}"
    done
    FAILED=1
fi

# 验证输出格式
echo ""
echo "检查输出格式 (预期 ${#EXPECTED_EXPORTS[@]} 种):"
MISSING_EXPORTS=()
for fmt in "${EXPECTED_EXPORTS[@]}"; do
    if ! echo "${OUTPUT}" | grep -q "^  ${fmt} "; then
        MISSING_EXPORTS+=("${fmt}")
    fi
done

if [[ ${#MISSING_EXPORTS[@]} -eq 0 ]]; then
    echo "  PASS: 所有 ${#EXPECTED_EXPORTS[@]} 种输出格式均已注册"
else
    echo "  FAIL: 缺少 ${#MISSING_EXPORTS[@]} 种输出格式:"
    for fmt in "${MISSING_EXPORTS[@]}"; do
        echo "    - ${fmt}"
    done
    FAILED=1
fi

# 特别验证 Issue #395 中提到的格式
echo ""
echo "验证 Issue #395 核心格式:"
ISSUE_FORMATS=("word" "wb98" "wb86" "wbnewage" "jd" "xywb" "qqwb" "win10mswb")
for fmt in "${ISSUE_FORMATS[@]}"; do
    if echo "${OUTPUT}" | grep -q "^  ${fmt} "; then
        echo "  PASS: ${fmt}"
    else
        echo "  FAIL: ${fmt} 缺失!"
        FAILED=1
    fi
done

echo ""
echo "检查已从列表移除的格式:"
# 微信输入法词库已加密，不应出现在词库列表中（底层代码逻辑保留）
if echo "${OUTPUT}" | grep -q "^  wetype "; then
    echo "  FAIL: wetype 仍出现在列表中（应因加密移除）"
    FAILED=1
else
    echo "  PASS: wetype（微信输入法词库已加密）已从列表移除"
fi

echo ""
if [[ ${FAILED} -eq 0 ]]; then
    echo "=== 全部验证通过 ==="
    exit 0
else
    echo "=== 存在格式缺失，验证失败 ==="
    exit 1
fi

#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
# Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
# Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
# See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
# 测试辅助函数库
# 用途：提供词库转换集成测试所需的核心功能函数
# 包括：转换器调用、文件比较、错误处理等

set -euo pipefail

# 防止重复加载
if [[ -n "${TEST_HELPERS_LOADED:-}" ]]; then
    return 0
fi
TEST_HELPERS_LOADED=true

# ============================================================================
# 全局变量
# ============================================================================

# CLI 二进制路径（Rust 原生二进制，相对于仓库根目录）
# 设置 IMEWL_CLI 后可对任意实现跑同一套用例。
# IMEWL_CLI 可以是绝对路径、相对仓库根目录的路径，或 PATH 中的命令名。
readonly CONVERTER_CLI="target/release/imewlconverter"

# 函数：输出 CLI 命令前缀（每行一个 argv 元素）
cli_command() {
    local cli="${IMEWL_CLI:-${CONVERTER_CLI}}"
    if [[ "${cli}" != /* && ! "${cli}" =~ ^[A-Za-z]:[/\\] && "${cli}" == */* ]]; then
        cli="$(get_repo_root)/${cli}"
    fi
    echo "${cli}"
}

# 函数：校验 CLI 是否可用
check_cli() {
    local cli="${IMEWL_CLI:-}"
    if [[ -n "${cli}" && "${cli}" != /* && ! "${cli}" =~ ^[A-Za-z]:[/\\] && "${cli}" != */* ]]; then
        if ! command -v "${cli}" >/dev/null 2>&1; then
            echo "错误: PATH 中找不到 CLI 命令: ${cli}" >&2
            return 1
        fi
    elif [[ ! -x "$(cli_command)" ]]; then
        echo "错误: CLI工具不存在或不可执行: $(cli_command)" >&2
        echo "请先构建项目: make build-cli-release（或设置 IMEWL_CLI）" >&2
        return 1
    fi
    return 0
}

# 函数：按超时调用 CLI（参数原样透传）
# 参数：$1 - 超时秒数；其余为 CLI 参数
invoke_cli() {
    local timeout="$1"
    shift
    local -a cli_cmd=()
    while IFS= read -r part; do
        cli_cmd+=("${part}")
    done < <(cli_command)

    if command -v timeout >/dev/null 2>&1; then
        timeout "${timeout}s" "${cli_cmd[@]}" "$@" 2>&1
    elif command -v gtimeout >/dev/null 2>&1; then
        gtimeout "${timeout}s" "${cli_cmd[@]}" "$@" 2>&1
    else
        "${cli_cmd[@]}" "$@" 2>&1
    fi
    return $?
}

# 超时时间（秒）
readonly DEFAULT_TIMEOUT=30

# diff选项检测（用于跨平台换行符兼容）
DIFF_STRIP_TRAILING_CR_SUPPORTED=false
if diff --help 2>&1 | grep -q -- '--strip-trailing-cr'; then
    DIFF_STRIP_TRAILING_CR_SUPPORTED=true
fi

# ============================================================================
# 工具函数
# ============================================================================

# 函数：获取脚本所在目录的绝对路径
# 返回：tests/integration 目录的绝对路径
get_integration_dir() {
    local script_dir
    script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
    echo "${script_dir}"
}

# 函数：获取仓库根目录的绝对路径
# 返回：仓库根目录的绝对路径
get_repo_root() {
    local integration_dir
    integration_dir="$(get_integration_dir)"
    echo "$(cd "${integration_dir}/../.." && pwd)"
}

# 函数：确保目录存在
# 参数：$1 - 目录路径
ensure_dir() {
    local dir_path="$1"
    if [[ ! -d "${dir_path}" ]]; then
        mkdir -p "${dir_path}"
    fi
}

# 函数：检查文件是否存在
# 参数：$1 - 文件路径
# 返回：0=存在, 1=不存在
file_exists() {
    local file_path="$1"
    [[ -f "${file_path}" ]]
}

# ============================================================================
# 转换器相关函数
# ============================================================================

# 函数：运行词库转换器
# 参数：
#   $1 - 输入文件路径
#   $2 - 源格式代码
#   $3 - 目标格式代码
#   $4 - 输出文件路径
#   $5 - 超时时间（可选，默认30秒）
#   $6 - 格式选项（可选，用于自定义格式，如"213 ,nyyy"）
#   $@ - 额外参数（第7个参数开始，每个参数作为单独的位置参数）
# 返回：0=成功, 非0=失败
run_converter() {
    local input_file="$1"
    local source_format="$2"
    local target_format="$3"
    local output_file="$4"
    local timeout="${5:-${DEFAULT_TIMEOUT}}"
    local format_options="${6:-}"
    shift 6  # 移除前6个参数，剩下的都是额外参数
    
    # 检查CLI工具是否存在
    check_cli || return 1

    # 检查输入文件是否存在
    if [[ ! -f "${input_file}" ]]; then
        echo "错误: 输入文件不存在: ${input_file}" >&2
        return 1
    fi
    
    # 确保输出目录存在
    local output_dir
    output_dir="$(dirname "${output_file}")"
    ensure_dir "${output_dir}"
    
    # 构建命令参数（新格式：GNU 风格）
    local cmd_args=(-i "${source_format}" -o "${target_format}" -O "${output_file}")

    # 如果提供了格式选项，添加 -F 参数（自定义格式）
    if [[ -n "${format_options}" ]]; then
        cmd_args+=("-F" "${format_options}")
    fi

    # 添加额外参数
    while [[ $# -gt 0 ]]; do
        cmd_args+=("$1")
        shift
    done

    # 添加输入文件（位置参数，放在最后）
    cmd_args+=("${input_file}")
    
    # 调用转换器（使用timeout命令限制执行时间）
    # CLI工具新格式：-i 格式 -o 格式 -O 输出文件 [额外参数] 输入文件
    invoke_cli "${timeout}" "${cmd_args[@]}"
}

# 函数：以原始参数调用 CLI（用于 --help / --json / 退出码等契约测试）
# 参数：$1 - 超时秒数；其余原样作为 CLI 参数，不追加 -i/-o/-O 与输入文件
run_cli_raw() {
    local timeout="$1"
    shift
    check_cli || return 1
    invoke_cli "${timeout}" "$@"
}

# ============================================================================
# 文件比较函数
# ============================================================================

# 函数：比较两个文件是否相同
# 参数：
#   $1 - 预期文件路径
#   $2 - 实际文件路径
# 返回：0=相同, 1=不同
# 输出：如果不同，输出diff结果
compare_files() {
    local expected_file="$1"
    local actual_file="$2"
    
    # 检查文件是否存在
    if [[ ! -f "${expected_file}" ]]; then
        echo "错误: 预期文件不存在: ${expected_file}" >&2
        return 1
    fi
    
    if [[ ! -f "${actual_file}" ]]; then
        echo "错误: 实际文件不存在: ${actual_file}" >&2
        return 1
    fi
    
    # 使用diff比较文件
    # -u: 统一格式输出
    # -w: 忽略空白字符的差异
    # --label: 为输出添加标签，使其更易读
    local -a diff_options=(-u -w \
        --label="预期输出" "${expected_file}" \
        --label="实际输出" "${actual_file}")

    if [[ "${DIFF_STRIP_TRAILING_CR_SUPPORTED}" == "true" ]]; then
        diff_options+=(--strip-trailing-cr)
    fi

    if diff "${diff_options[@]}" >/dev/null 2>&1; then
        return 0
    else
        # 文件不同，输出差异
        echo "文件差异详情："
        diff "${diff_options[@]}" || true
        return 1
    fi
}

# 函数：比较微软拼音格式文件（处理动态GUID）
# 参数：
#   $1 - 预期文件路径
#   $2 - 实际文件路径
# 返回：0=相同, 1=不同
compare_mspy_files() {
    local expected_file="$1"
    local actual_file="$2"
    
    # 检查文件是否存在
    if [[ ! -f "${expected_file}" ]]; then
        echo "错误: 预期文件不存在: ${expected_file}" >&2
        return 1
    fi
    
    if [[ ! -f "${actual_file}" ]]; then
        echo "错误: 实际文件不存在: ${actual_file}" >&2
        return 1
    fi
    
    # 创建临时文件，将GUID替换为固定值进行比较
    local temp_expected
    temp_expected=$(mktemp)
    local temp_actual
    temp_actual=$(mktemp)
    
    # 处理预期文件：将GUID替换为固定值
    sed 's/<ns1:DictionaryGUID>{.*}<\/ns1:DictionaryGUID>/<ns1:DictionaryGUID>{FIXED-GUID}<\/ns1:DictionaryGUID>/g' "${expected_file}" > "${temp_expected}"
    
    # 处理实际文件：将GUID替换为固定值
    sed 's/<ns1:DictionaryGUID>{.*}<\/ns1:DictionaryGUID>/<ns1:DictionaryGUID>{FIXED-GUID}<\/ns1:DictionaryGUID>/g' "${actual_file}" > "${temp_actual}"
    
    # 使用diff比较处理后的文件
    local -a diff_options=(-u -w \
        --label="预期输出" "${temp_expected}" \
        --label="实际输出" "${temp_actual}")

    if [[ "${DIFF_STRIP_TRAILING_CR_SUPPORTED}" == "true" ]]; then
        diff_options+=(--strip-trailing-cr)
    fi

    if diff "${diff_options[@]}" >/dev/null 2>&1; then
        # 清理临时文件
        rm -f "${temp_expected}" "${temp_actual}"
        return 0
    else
        # 文件不同，输出差异
        echo "文件差异详情（GUID已标准化）："
        diff "${diff_options[@]}" || true
        # 清理临时文件
        rm -f "${temp_expected}" "${temp_actual}"
        return 1
    fi
}

# 函数：按字节掩码比较含时间戳等动态字段的二进制文件
# 掩码文件每行一个十进制字节偏移；比较前把两侧这些偏移统一清零。
compare_masked_files() {
    local expected_file="$1"
    local actual_file="$2"
    local mask_file="$3"
    local temp_expected
    temp_expected=$(mktemp)
    local temp_actual
    temp_actual=$(mktemp)

    # 原生 Windows python3 打不开 MSYS 路径（/d/...、/tmp/...），有 cygpath 时统一转为原生路径；
    # python3 执行失败必须返回失败，不能拿未生成的空临时文件比较造成假通过。
    local py_expected="${expected_file}" py_temp_expected="${temp_expected}"
    local py_actual="${actual_file}" py_temp_actual="${temp_actual}" py_mask="${mask_file}"
    if command -v cygpath >/dev/null 2>&1; then
        py_expected="$(cygpath -w "${expected_file}")"
        py_temp_expected="$(cygpath -w "${temp_expected}")"
        py_actual="$(cygpath -w "${actual_file}")"
        py_temp_actual="$(cygpath -w "${temp_actual}")"
        py_mask="$(cygpath -w "${mask_file}")"
    fi

    if ! python3 - "$py_expected" "$py_temp_expected" "$py_actual" "$py_temp_actual" "$py_mask" <<'PY'
import sys
offsets = [int(x) for x in open(sys.argv[5], encoding='utf-8') if x.strip()]
for src, dst in ((sys.argv[1], sys.argv[2]), (sys.argv[3], sys.argv[4])):
    data = bytearray(open(src, 'rb').read())
    for off in offsets:
        if off < len(data):
            data[off] = 0
    open(dst, 'wb').write(data)
PY
    then
        rm -f "${temp_expected}" "${temp_actual}"
        echo "错误: python3 掩码比较执行失败（请确认环境装有可用的 Python 3）" >&2
        return 1
    fi

    local result=0
    compare_files "${temp_expected}" "${temp_actual}" || result=1
    rm -f "${temp_expected}" "${temp_actual}"
    return "${result}"
}

# 函数：生成文件的详细比较报告
# 参数：
#   $1 - 预期文件路径
#   $2 - 实际文件路径
# 输出：详细的差异信息
generate_diff_report() {
    local expected_file="$1"
    local actual_file="$2"
    
    echo "=========================================="
    echo "文件比较报告"
    echo "=========================================="
    echo "预期文件: ${expected_file}"
    echo "实际文件: ${actual_file}"
    echo ""
    
    if compare_files "${expected_file}" "${actual_file}"; then
        echo "✓ 文件内容完全一致"
        return 0
    else
        echo "✗ 文件内容存在差异"
        echo ""
        return 1
    fi
}

# ============================================================================
# 错误处理函数
# ============================================================================

# 函数：处理转换错误
# 参数：
#   $1 - 测试用例名称
#   $2 - 错误消息
handle_converter_error() {
    local test_name="$1"
    local error_msg="$2"
    
    echo "=========================================="
    echo "转换失败: ${test_name}"
    echo "=========================================="
    echo "${error_msg}"
    echo ""
}

# 函数：处理文件不存在错误
# 参数：
#   $1 - 文件路径
#   $2 - 文件类型描述（如"输入文件"、"预期输出"）
handle_file_not_found() {
    local file_path="$1"
    local file_type="${2:-文件}"
    
    echo "错误: ${file_type}不存在: ${file_path}" >&2
}

# ============================================================================
# 测试结果结构
# ============================================================================

# 函数：创建测试结果对象（使用关联数组模拟）
# 参数：
#   $1 - 测试名称
#   $2 - 是否通过（true/false）
#   $3 - 执行时间（秒）
#   $4 - 错误信息（可选）
# 输出：格式化的测试结果字符串
create_test_result() {
    local test_name="$1"
    local passed="$2"
    local duration="$3"
    local error_msg="${4:-}"
    
    # 输出格式: NAME|PASSED|DURATION|ERROR_MSG
    echo "${test_name}|${passed}|${duration}|${error_msg}"
}

# 函数：解析测试结果字符串
# 参数：$1 - 测试结果字符串
# 输出：按行输出各个字段
parse_test_result() {
    local result="$1"
    
    IFS='|' read -r name passed duration error_msg <<< "${result}"
    
    echo "测试名称: ${name}"
    echo "是否通过: ${passed}"
    echo "执行时间: ${duration}秒"
    if [[ -n "${error_msg}" ]]; then
        echo "错误信息: ${error_msg}"
    fi
}

# ============================================================================
# 导出函数供外部使用
# ============================================================================

# 注意：Bash不支持直接导出函数，但可以通过source方式引入
# 调用方式：source lib/test-helpers.sh
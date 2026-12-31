#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
# Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
# Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
# See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
# 全量重生成集成测试的静态样本与金样
#
# 用法（在仓库任意位置执行）：
#   bash tests/integration/scripts/regenerate-all-goldens.sh
#   IMEWL_CLI=/path/to/another/cli bash tests/integration/scripts/regenerate-all-goldens.sh
#
# 依据各套件的 test-config.yaml 逐条执行被测 CLI，把产物直接写成 expected 文件。
# 5-imports-all 的输入样本来自 6-exports-all 的导出金样（复制，不重新运行），
# 保证"导出 → 导入"回读链路使用完全相同的静态数据。
# 默认使用 host 原生 release CLI（target/release/imewlconverter）；设置 IMEWL_CLI
# 可用于核对另一实现是否产出相同金样。

set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
INTEGRATION_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
cd "${INTEGRATION_DIR}"

# shellcheck source=../lib/yaml-parser.sh
source "${INTEGRATION_DIR}/lib/yaml-parser.sh"
# shellcheck source=../lib/test-helpers.sh
source "${INTEGRATION_DIR}/lib/test-helpers.sh"

check_cli || exit 1
CLI_CMD=()
while IFS= read -r part; do
    CLI_CMD+=("${part}")
done < <(cli_command)

mkdir -p test-output test-output/dir-out
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "${TMP_DIR}"' EXIT

PASS=0
FAIL=0

# 依据一条解析后的用例记录运行 CLI 并写出金样
# 参数：$1 - 记录；$2 - 该套件的全局 format_options
regenerate_case() {
    local record="$1" format_opts="$2"
    IFS=$'\x1f' read -r name description enabled timeout input_file input_format output_format expected_file tags expect_exit cli_mode stdout_expected compare_mask extra_args <<< "${record}"

    [[ "${enabled}" == "false" ]] && return 0

    local -a args=()
    local -a extra=()
    local output_index=-1
    if [[ -n "${extra_args}" ]]; then
        IFS=$'\x1e' read -ra extra <<< "${extra_args}"
    fi

    if [[ "${cli_mode}" == "true" ]]; then
        args+=("${extra[@]}")
    else
        [[ -z "${expected_file}" ]] && return 0
        args+=(-i "${input_format}" -o "${output_format}" -O "${expected_file}")
        output_index=5
        if [[ -n "${format_opts}" ]]; then
            args+=(-F "${format_opts}")
        fi
        args+=("${extra[@]}")
        args+=("${input_file}")
        mkdir -p "$(dirname "${expected_file}")"
    fi

    local -a runner=("${CLI_CMD[@]}")
    if command -v timeout >/dev/null 2>&1; then
        runner=(timeout "${timeout}s" "${runner[@]}")
    fi

    local exit_code=0
    if [[ -n "${stdout_expected}" ]]; then
        mkdir -p "$(dirname "${stdout_expected}")"
        "${runner[@]}" "${args[@]}" >"${stdout_expected}" 2>&1 || exit_code=$?
        # 运行期命令替换会剥离尾部换行，金样同步剥离后再比较
        python3 -c 'import sys; d=open(sys.argv[1],"rb").read(); open(sys.argv[1],"wb").write(d.rstrip(b"\r\n"))' "${stdout_expected}"
    elif [[ -n "${compare_mask}" ]]; then
        # 含时间戳等动态字节的二进制格式：运行两次，把两轮之间变化的字节偏移写入掩码
        mkdir -p "$(dirname "${expected_file}")" "$(dirname "${compare_mask}")"
        local first="${TMP_DIR}/mask-first.bin"
        local second="${TMP_DIR}/mask-second.bin"
        args[output_index]="${first}"
        "${runner[@]}" "${args[@]}" >/dev/null 2>&1 || exit_code=$?
        sleep 1
        args[output_index]="${second}"
        "${runner[@]}" "${args[@]}" >/dev/null 2>&1 || exit_code=$?
        cp "${first}" "${expected_file}"
        python3 - "${first}" "${second}" "${compare_mask}" <<'PY'
import sys
a, b = open(sys.argv[1], 'rb').read(), open(sys.argv[2], 'rb').read()
# 时间戳类字段按 4 字节字对齐展开，避免「生成金样」与「日后运行」相隔较久时
# 高位字节变化导致假失败
words = {(i // 4) * 4 for i in range(min(len(a), len(b))) if a[i] != b[i]}
offsets = sorted(o for w in words for o in range(w, w + 4))
open(sys.argv[3], 'w', encoding='utf-8').write(''.join(str(x) + '\n' for x in offsets))
PY
    else
        "${runner[@]}" "${args[@]}" >/dev/null 2>&1 || exit_code=$?
    fi

    if [[ "${exit_code}" -ne "${expect_exit:-0}" ]]; then
        echo "  FAIL: ${name} 期望退出码 ${expect_exit:-0}，实际 ${exit_code}"
        FAIL=$((FAIL + 1))
    else
        PASS=$((PASS + 1))
    fi
}

regenerate_suite() {
    local config="$1"
    local format_opts
    format_opts=$(get_yaml_value "${config}" "format_options" || echo "")
    echo "套件: $(basename "$(dirname "${config}")")"
    while IFS= read -r record; do
        regenerate_case "${record}" "${format_opts}"
    done < <(extract_test_cases_simple "${config}")
}

# 1) 导出金样（6-exports-all）
regenerate_suite "${INTEGRATION_DIR}/test-cases/6-exports-all/test-config.yaml"

# 2) 由导出金样派生导入样本（5-imports-all）
"${CLI_CMD[@]}" --list-formats --json > test-output/formats.json
python3 - <<'PY'
import json, pathlib, shutil
root = pathlib.Path('test-cases')
imports = {x['id'] for x in json.load(open('test-output/formats.json'))['importFormats']}
real = {'bdpybin', 'qcel', 'qpyd', 'bdict', 'rimedb', 'uwl', 'jdmb', 'ld2', 'emoji', 'wetype'}
gen_dir = root / '5-imports-all/source/gen'
gen_dir.mkdir(parents=True, exist_ok=True)
for f in sorted(imports - real):
    src = root / f'6-exports-all/expected/x-{f}.expected'
    if not src.exists():
        print(f'  FAIL: 缺少导出金样 {src}')
        continue
    shutil.copyfile(src, gen_dir / f'{f}.sample')
PY

# 3) 其余套件金样
for suite in 5-imports-all 7-options 8-cli-contract; do
    regenerate_suite "${INTEGRATION_DIR}/test-cases/${suite}/test-config.yaml"
done

echo ""
echo "结果: 通过 ${PASS}，失败 ${FAIL}"
[[ ${FAIL} -eq 0 ]] || exit 1

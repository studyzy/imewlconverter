#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
# Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
# Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
# See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
# 导出 GUI 等价性测试的用例清单（gui-manifest.json）。
#
# 数据源：lib/yaml-parser.sh 的 extract_test_cases_simple，直接消费 14 字段 US(0x1F)
# 分隔记录（与 run-tests.sh / regenerate-all-goldens.sh 相同），不经 parse_test_case_string
# （后者只输出 9 个字段，会丢掉 compare_mask / extra_args 等）。
#
# 路径规则：
#   - input_file / expected / compare_mask / stdout_expected 由解析器规范化为绝对路径，
#     这里改回相对仓库根，保证 git diff --exit-code 漂移门禁在本机与 CI 都可复现。
#   - extra_args 逐字保留（-c: / -mc: 相对路径不转换，workdir=tests/integration）。
#
# 用法：bash tests/integration/scripts/export-gui-manifest.sh
# 输出：tests/integration/gui-manifest.json（键序固定、用例按 suite+name 排序）

set -euo pipefail

INTEGRATION_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
REPO_ROOT="$(cd "${INTEGRATION_DIR}/../.." && pwd)"

# shellcheck source=../lib/yaml-parser.sh
source "${INTEGRATION_DIR}/lib/yaml-parser.sh"

SUITES=(1-imports 2-exports 3-advanced 4-regression 5-imports-all 6-exports-all 7-options)
OUTPUT="${INTEGRATION_DIR}/gui-manifest.json"
TMP_RECORDS="$(mktemp)"
trap 'rm -f "${TMP_RECORDS}"' EXIT

# 把解析器给出的绝对路径转成相对仓库根的路径（POSIX 分隔符、无 ./ 前缀）。
to_repo_relative() {
    local path="$1"
    [[ -z "${path}" ]] && { echo ""; return 0; }
    python3 -c '
import os, sys
root, path = sys.argv[1], sys.argv[2]
print(os.path.relpath(os.path.normpath(path), root).replace(os.sep, "/"))
' "${REPO_ROOT}" "${path}"
}

for suite in "${SUITES[@]}"; do
    config="${INTEGRATION_DIR}/test-cases/${suite}/test-config.yaml"
    [[ -f "${config}" ]] || { echo "错误: 缺少 ${config}" >&2; exit 1; }

    # format_options 是套件级字段，由 get_yaml_value 单独读取；CLI 上落到 -F。
    format_options="$(get_yaml_value "${config}" "format_options" || true)"

    # 每条记录写成 TSV 行（字段内不含 TAB/US/RS 之外的控制字符）；
    # 用 python3 统一生成 JSON，避免 shell 处理引号/中文/管道符出错。
    while IFS=$'\x1f' read -r name description enabled timeout input_file \
        input_format output_format expected_file tags expect_exit cli_mode \
        stdout_expected compare_mask extra_args; do
        [[ "${enabled}" == "false" ]] && continue
        [[ "${cli_mode}" == "true" ]] && continue

        rel_input="$(to_repo_relative "${input_file}")"
        rel_expected="$(to_repo_relative "${expected_file}")"
        rel_mask=""
        [[ -n "${compare_mask}" ]] && rel_mask="$(to_repo_relative "${compare_mask}")"
        rel_stdout=""
        [[ -n "${stdout_expected}" ]] && rel_stdout="$(to_repo_relative "${stdout_expected}")"

        # 字段间用 US(0x1F)，extra_args / tags 内部保留各自分隔符（RS 0x1E / 逗号）。
        printf '%s\x1f%s\x1f%s\x1f%s\x1f%s\x1f%s\x1f%s\x1f%s\x1f%s\x1f%s\x1f%s\x1f%s\x1f%s\x1f%s\x1f%s\x1f%s\n' \
            "${suite}" "${name}" "${description}" "${tags}" "${timeout}" \
            "${format_options}" "${rel_input}" "${input_format}" "${output_format}" \
            "${rel_expected}" "${rel_mask}" "${rel_stdout}" "${expect_exit:-0}" \
            "${cli_mode}" "${extra_args}" \
            "$([[ "${output_format}" == "mspy" ]] && echo true || echo false)" \
            >> "${TMP_RECORDS}"
    done < <(extract_test_cases_simple "${config}")
done

python3 - "${REPO_ROOT}" "${TMP_RECORDS}" "${OUTPUT}" <<'PY'
import json, os, sys

repo_root, records_path, output = sys.argv[1], sys.argv[2], sys.argv[3]
US, RS = "\x1f", "\x1e"

cases = []
with open(records_path, encoding="utf-8") as f:
    for line in f:
        parts = line.rstrip("\n").split(US)
        if len(parts) != 16:
            raise SystemExit(f"字段数异常 ({len(parts)}): {line!r}")
        (suite, name, description, tags, timeout, format_options,
         input_file, input_format, output_format, expected, compare_mask,
         stdout_expected, expect_exit, cli_mode, extra_args,
         mspy_guid_normalize) = parts

        # 只保留解析器已规范化的四个路径字段为仓库相对；extra_args 逐字保留。
        for label, path in (("input_file", input_file), ("expected", expected),
                            ("compare_mask", compare_mask),
                            ("stdout_expected", stdout_expected)):
            if path and (os.path.isabs(path) or path.startswith("/")):
                raise SystemExit(f"{label} 含绝对路径: {path}")
            if path and not os.path.isfile(os.path.join(repo_root, path)):
                raise SystemExit(f"{label} 指向不存在的文件: {path}")

        cases.append({
            "suite": suite,
            "name": name,
            "description": description,
            "tags": [t for t in tags.split(",") if t],
            "timeout": int(timeout),
            "workdir": "tests/integration",
            "input_file": input_file,
            "input_format": input_format,
            "output_format": output_format,
            "expected": expected,
            "compare_mask": compare_mask or None,
            "format_options": format_options,
            "extra_args": extra_args.split(RS) if extra_args else [],
            "expect_exit": int(expect_exit),
            "stdout_expected": stdout_expected or None,
            "cli_mode": cli_mode == "true",
            "mspy_guid_normalize": mspy_guid_normalize == "true",
        })

# 稳定排序 + 固定键序，保证 git diff --exit-code 可复现。
cases.sort(key=lambda c: (c["suite"], c["name"]))
manifest = {
    "schema": 1,
    "source": "tests/integration/test-cases/1-imports..7-options (extract_test_cases_simple)",
    "workdir": "tests/integration",
    "cases": cases,
}
with open(output, "w", encoding="utf-8", newline="\n") as f:
    json.dump(manifest, f, ensure_ascii=False, indent=2, separators=(",", ": "))
    f.write("\n")
print(f"已生成 {output}：{len(cases)} 条用例")
PY

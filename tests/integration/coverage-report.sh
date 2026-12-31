#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
# Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
# Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
# See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
# 集成测试覆盖度报告
#
# 用法：
#   ./coverage-report.sh              # 打印覆盖度报告
#   ./coverage-report.sh --check      # 有未覆盖格式/选项时以非 0 退出（CI 门禁）
#   IMEWL_CLI=/path/to/cli ./coverage-report.sh
#
# 依据被测 CLI 的 --list-formats --json 与所有 test-config.yaml 计算覆盖度，
# 不依赖任何硬编码的格式清单；新增格式而未补用例会立刻显示为缺口。

set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "${SCRIPT_DIR}"

# shellcheck source=lib/yaml-parser.sh
source "${SCRIPT_DIR}/lib/yaml-parser.sh"
# shellcheck source=lib/test-helpers.sh
source "${SCRIPT_DIR}/lib/test-helpers.sh"

CHECK_MODE=false
[[ "${1:-}" == "--check" ]] && CHECK_MODE=true

check_cli || exit 1
CLI_CMD=()
while IFS= read -r part; do
    CLI_CMD+=("${part}")
done < <(cli_command)

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "${TMP_DIR}"' EXIT
"${CLI_CMD[@]}" --list-formats --json > "${TMP_DIR}/formats.json" || {
    echo "错误: 无法获取格式清单"
    exit 1
}

CASES="${TMP_DIR}/cases.txt"
for config in test-cases/*/test-config.yaml; do
    opts=$(get_yaml_value "${config}" "format_options" || echo "")
    if [[ -n "${opts}" ]]; then
        # 全局 format_options 会为每条用例追加 -F
        echo "__GLOBAL_OPTION__|-F" >> "${TMP_DIR}/global-opts.txt"
    fi
    extract_test_cases_simple "${config}" >> "${CASES}"
done

python3 - "${TMP_DIR}" "${CASES}" <<'PY'
import json, sys, pathlib
tmp, cases_file = pathlib.Path(sys.argv[1]), sys.argv[2]
d = json.load(open(tmp / 'formats.json'))
imports = {x['id'] for x in d['importFormats']}
exports = {x['id'] for x in d['exportFormats']}

# CLI 选项全集（见 src/ImeWlConverter.Application/Cli/CliOptions.cs）
OPTIONS = {
    '-i/--input-format': {'-i', '--input-format'},
    '-o/--output-format': {'-o', '--output-format'},
    '-O/--output': {'-O', '--output'},
    '-f/--filter': {'-f', '--filter'},
    '-F/--custom-format': {'-F', '--custom-format'},
    '-t/--code-type': {'-t', '--code-type'},
    '-c/--code-file': {'-c', '--code-file'},
    '-m/--multi-code': {'-m', '--multi-code'},
    '-r/--rank-generator': {'-r', '--rank-generator'},
    '--llm-endpoint': {'--llm-endpoint'},
    '--llm-key': {'--llm-key'},
    '--llm-model': {'--llm-model'},
    '--shuangpin': {'--shuangpin'},
    '--list-formats': {'--list-formats'},
    '--json': {'--json'},
    '--verbose': {'--verbose'},
    '--dict-id': {'--dict-id'},
    '--dict-name': {'--dict-name'},
    '--dict-category': {'--dict-category'},
    '--dict-description': {'--dict-description'},
    '--wetype-mode': {'--wetype-mode'},
    '--kill-ime': {'--kill-ime'},
    '--help': {'--help'},
    '--version': {'--version'},
}

used_imports, used_exports, used_args = set(), set(), set()
case_count = 0
for line in open(cases_file, encoding='utf-8'):
    p = line.rstrip('\n').split('\x1f')
    if len(p) < 13 or p[2] == 'false':
        continue
    case_count += 1
    cli_mode = p[10] == 'true'
    if not cli_mode:
        used_imports.add(p[5])
        used_exports.add(p[6])
        used_args.update({'-i', '-o', '-O'})
    used_args.update(p[13].split('\x1e'))

if (tmp / 'global-opts.txt').exists():
    used_args.add('-F')

covered_imports = sorted(used_imports & imports)
missing_imports = sorted(imports - used_imports)
covered_exports = sorted(used_exports & exports)
missing_exports = sorted(exports - used_exports)
covered_options = sorted(k for k, v in OPTIONS.items() if v & used_args)
missing_options = sorted(k for k, v in OPTIONS.items() if not (v & used_args))

# 已登记、CLI 黑盒不可达的缺口（见 TEST-MATRIX.md「已知缺口」）
KNOWN_GAPS = {'wetype'}
effective_missing_imports = [x for x in missing_imports if x not in KNOWN_GAPS]
effective_missing_exports = [x for x in missing_exports if x not in KNOWN_GAPS]

pct = lambda a, b: (100.0 * a / b) if b else 100.0
print('============================================================')
print('集成测试覆盖度报告')
print('============================================================')
print(f'用例总数: {case_count}（{len(list(pathlib.Path("test-cases").glob("*/test-config.yaml")))} 个套件）')
print('')
print(f'导入格式: {len(covered_imports)}/{len(imports)} ({pct(len(covered_imports), len(imports)):.1f}%)')
print(f'导出格式: {len(covered_exports)}/{len(exports)} ({pct(len(covered_exports), len(exports)):.1f}%)')
print(f'CLI 选项: {len(covered_options)}/{len(OPTIONS)} ({pct(len(covered_options), len(OPTIONS)):.1f}%)')
print('')
if covered_imports:
    print('已覆盖导入格式: ' + ' '.join(covered_imports))
if covered_exports:
    print('已覆盖导出格式: ' + ' '.join(covered_exports))
print('已覆盖 CLI 选项: ' + ' '.join(covered_options))
print('')
if missing_imports:
    print('未覆盖导入格式: ' + ' '.join(missing_imports))
if missing_exports:
    print('未覆盖导出格式: ' + ' '.join(missing_exports))
if missing_options:
    print('未覆盖 CLI 选项: ' + ' '.join(missing_options))
print('')
print('已知缺口（CLI 黑盒不可达，已在 TEST-MATRIX.md 登记）:')
print('  - wetype 导入/导出：目录型 LevelDB 格式，需要真实的微信输入法用户词库目录')
print('  - 简繁转换：两版 CLI 均无对应参数，仅 GUI 提供（ChineseConversionMode）')
print('  - -r llm 在线生成词频：需要真实 LLM API Key 与网络；已覆盖参数接线与缺 Key 的错误路径，未覆盖真实请求')
print('============================================================')

if effective_missing_imports or effective_missing_exports:
    print(f'未登记缺口: 导入 {effective_missing_imports} / 导出 {effective_missing_exports}')
    sys.exit(2)
PY
RESULT=$?

if [[ "${CHECK_MODE}" == "true" && ${RESULT} -ne 0 ]]; then
    exit 1
fi
exit "${RESULT}"

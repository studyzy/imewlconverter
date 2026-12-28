#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
# Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
# Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
# See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
# ============================================================================
# 外部参考 CLI 差分校验（净室重写专用，手动开发工具）
# ============================================================================
# 用途：从外部参考仓库 /code/studyzy/imewlconverter_csharp 运行 C# 参考 CLI，
#       与本地 Rust CLI（imewlconverter）逐一对比：
#         - 退出码
#         - stdout / stderr 字节
#         - --json 输出结构（jq -S 规范化后比较，忽略键顺序与空白）
#         - 导入 / 过滤 / 导出计数（取自 --json result 或人读成功摘要）
#         - 导出产物字节（cmp，必要时对已知随机字段做规范化）
#       用例数据全部取自 tests/integration/test-cases 下已有夹具（含其
#       test-config.yaml 引用的数据夹具，默认在 data/fixtures/）。
#
# 净室边界：
#   - 参考仓库仅作为只读行为参考：不复制任何 C# 源码进本仓库；
#     未预构建时只在参考仓库生成 bin/obj 构建产物，不改动其源码。
#   - 本脚本位于 tools/，不被 Makefile、CI、tests/integration 脚本引用；
#     必须显式传 --run 才会执行，杜绝被常规构建/测试链意外调用。
#   - 需要 .NET SDK 仅用于开发验证；常规构建/测试/集成测试均不依赖 .NET。
#
# 用法：
#   ./tools/diff-reference.sh --run [选项]
#
# 选项：
#   --run                 必需。显式确认执行（不带则只打印帮助）
#   --report <path>       除 stdout 外，把完整报告另存一份（例：--report reports/diff-reference.txt）
#   --no-matrix           跳过 51 种导出格式全矩阵与导入矩阵，只跑契约/代表性选项用例
#   --rebuild             强制用 dotnet build 重建参考 CLI（默认复用已有产物）
#   --keep-artifacts      保留临时工件目录（stdout/stderr/exit/out.bin），便于排查差异
#   -v, --verbose         显示每个用例的执行状态
#   -h, --help            显示本帮助
#
# 环境变量：
#   IMEWL_REFERENCE_REPO  参考仓库路径（默认 /code/studyzy/imewlconverter_csharp）
#   IMEWL_REFERENCE_DLL   已构建的参考 CLI dll 路径（设置后跳过查找/构建）
#   IMEWL_RUST_CLI        Rust CLI 可执行文件路径（默认按 PATH / target/{debug,release} 查找）
#   IMEWL_FIXTURE_DIR     迁移后的夹具目录（优先于此路径解析旧 Test/ 夹具名）
#   IMEWL_DIFF_TIMEOUT    单条用例超时秒数（默认 60）
#   NO_COLOR=1            关闭彩色状态输出
#
# 前置条件：bash、dotnet（参考 CLI 未预构建时）、jq、cmp/diff；python3 非必需。
#
# 退出码：0=0 差异；1=存在差异或隔离核查失败；2=环境/参数错误。
# ============================================================================

set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

# 复用集成测试的彩色输出函数（风格对齐 tests/integration/*.sh）
# shellcheck source=../tests/integration/lib/color-output.sh
if [[ -f "${REPO_ROOT}/tests/integration/lib/color-output.sh" ]]; then
    source "${REPO_ROOT}/tests/integration/lib/color-output.sh"
else
    # 数据资产迁移后该库若不存在，退化为纯文本输出
    print_info() { echo "信息: $1" >&2; }
    print_success() { echo "成功: $1" >&2; }
    print_error() { echo "错误: $1" >&2; }
    print_warning() { echo "警告: $1" >&2; }
    print_debug() { [[ "${VERBOSE:-false}" == "true" ]] && echo "[DEBUG] $1" >&2; return 0; }
fi
# color-output.sh 内会开启 -e；差分脚本需自行判定每条失败维度
set +e

VERBOSE=false
RUN_CONFIRMED=false
REPORT_PATH=""
NO_MATRIX=false
REBUILD=false
KEEP_ARTIFACTS=false

REFERENCE_REPO="${IMEWL_REFERENCE_REPO:-/code/studyzy/imewlconverter_csharp}"
REFERENCE_CSPROJ="${REFERENCE_REPO}/src/ImeWlConverterCmd/ImeWlConverterCmd.csproj"
REFERENCE_DLL_DEFAULT="${REFERENCE_REPO}/src/ImeWlConverterCmd/bin/Debug/net10.0/ImeWlConverterCmd.dll"
RUN_TIMEOUT="${IMEWL_DIFF_TIMEOUT:-60}"
TEST_CASES_DIR="${REPO_ROOT}/tests/integration/test-cases"

# 统计
TOTAL=0
PASS_CASES=0
DIFF_CASES=0
DIFF_DIMS=0
SKIP_CASES=0
ISOLATION_OK=true

# ============================================================================
# 帮助
# ============================================================================

show_help() {
    awk 'NR==1 { next } /^#/ { sub(/^# ?/, ""); print; next } { exit }' "${BASH_SOURCE[0]}"
}

parse_arguments() {
    while [[ $# -gt 0 ]]; do
        case "$1" in
            --run) RUN_CONFIRMED=true; shift ;;
            --report)
                [[ -n "${2:-}" ]] || { print_error "--report 需要路径参数"; exit 2; }
                REPORT_PATH="$2"; shift 2 ;;
            --no-matrix) NO_MATRIX=true; shift ;;
            --rebuild) REBUILD=true; shift ;;
            --keep-artifacts) KEEP_ARTIFACTS=true; shift ;;
            -v|--verbose) VERBOSE=true; shift ;;
            -h|--help) show_help; exit 0 ;;
            *) print_error "未知选项: $1"; show_help; exit 2 ;;
        esac
    done
    if [[ "${RUN_CONFIRMED}" != "true" ]]; then
        show_help
        echo ""
        print_warning "本脚本只能手动显式调用，请加 --run 执行（Makefile/CI/集成测试均不引用它）"
        exit 2
    fi
}

# ============================================================================
# 环境准备
# ============================================================================

WORK_DIR=""
REPORT_FILE=""
REF_RUN=()
RUST_RUN=()
TIMEOUT_BIN=""

setup() {
    command -v jq >/dev/null 2>&1 || { print_error "缺少 jq（用于 --json 结构与格式清单解析）"; exit 2; }
    command -v cmp >/dev/null 2>&1 || { print_error "缺少 cmp"; exit 2; }

    if command -v timeout >/dev/null 2>&1; then
        TIMEOUT_BIN="timeout"
    elif command -v gtimeout >/dev/null 2>&1; then
        TIMEOUT_BIN="gtimeout"
    fi

    [[ -d "${TEST_CASES_DIR}" ]] || { print_error "夹具目录不存在: ${TEST_CASES_DIR}"; exit 2; }

    # --- 参考 CLI（只读源码；仅允许生成构建产物） ---
    local ref_dll="${IMEWL_REFERENCE_DLL:-}"
    if [[ -z "${ref_dll}" ]]; then
        if [[ -f "${REFERENCE_DLL_DEFAULT}" && "${REBUILD}" != "true" ]]; then
            ref_dll="${REFERENCE_DLL_DEFAULT}"
        elif [[ "${REBUILD}" == "true" ]] || [[ -f "${REFERENCE_CSPROJ}" ]]; then
            command -v dotnet >/dev/null 2>&1 || { print_error "参考 CLI 未预构建且缺少 dotnet SDK"; exit 2; }
            print_info "在参考仓库构建参考 CLI（只生成 bin/obj 产物）..."
            if ! dotnet build "${REFERENCE_CSPROJ}" -c Debug --nologo -v:q >/dev/null 2>&1; then
                print_error "参考 CLI 构建失败: ${REFERENCE_CSPROJ}"
                exit 2
            fi
            ref_dll="${REFERENCE_DLL_DEFAULT}"
        fi
    fi
    [[ -f "${ref_dll}" ]] || { print_error "找不到参考 CLI: ${ref_dll:-（未设置 IMEWL_REFERENCE_DLL）}"; exit 2; }
    REF_RUN=(dotnet "${ref_dll}")

    # --- Rust CLI ---
    local rust_cli="${IMEWL_RUST_CLI:-}"
    if [[ -z "${rust_cli}" ]]; then
        if command -v imewlconverter >/dev/null 2>&1; then
            rust_cli="$(command -v imewlconverter)"
        else
            for candidate in \
                "${REPO_ROOT}/target/debug/imewlconverter" \
                "${REPO_ROOT}/target/release/imewlconverter" \
                "${REPO_ROOT}/target/debug/imewlconverter.exe" \
                "${REPO_ROOT}/target/release/imewlconverter.exe"; do
                if [[ -x "${candidate}" ]]; then rust_cli="${candidate}"; break; fi
            done
        fi
    fi
    [[ -n "${rust_cli}" && -x "${rust_cli}" ]] || {
        print_error "找不到 Rust CLI，请构建后设置 IMEWL_RUST_CLI=<imewlconverter 路径>"
        exit 2
    }
    # invoke 会 cd 到用例临时目录，相对路径会失效，统一转成绝对路径
    if [[ "${rust_cli}" != /* ]]; then
        rust_cli="$(cd "$(dirname "${rust_cli}")" && pwd)/$(basename "${rust_cli}")"
    fi
    RUST_RUN=("${rust_cli}")

    WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/imewl-diff-XXXXXX")"
    REPORT_FILE="${WORK_DIR}/report.txt"
    mkdir -p "${WORK_DIR}/cases"
    : > "${REPORT_FILE}"
}

emit() { echo "$*" >> "${REPORT_FILE}"; }

section() {
    emit ""
    emit "------------------------------------------------------------"
    emit "  $1"
    emit "------------------------------------------------------------"
    print_info "$1" >&2
}

# ============================================================================
# 隔离核查：确认常规构建/测试/CI 不引用本脚本
# ============================================================================

verify_isolation() {
    local -a targets=()
    local p
    for p in "${REPO_ROOT}/Makefile" "${REPO_ROOT}/.github/workflows" \
             "${REPO_ROOT}/tests/integration" "${REPO_ROOT}/scripts" \
             "${REPO_ROOT}/Cargo.toml"; do
        [[ -e "${p}" ]] && targets+=("${p}")
    done
    local hits=""
    if [[ ${#targets[@]} -gt 0 ]]; then
        hits="$(grep -R -l -F 'diff-reference' "${targets[@]}" 2>/dev/null || true)"
    fi
    emit ""
    emit "== 隔离核查（常规构建/测试/CI 不引用本脚本）=="
    if [[ -z "${hits}" ]]; then
        emit "  [PASS] Makefile / .github/workflows / tests/integration / scripts / Cargo.toml 中无 diff-reference 引用"
        emit "  [PASS] 脚本需 --run 显式执行，不进入 make build / make test / make integration-test 依赖链"
    else
        ISOLATION_OK=false
        emit "  [FAIL] 以下文件引用了 diff-reference（违反净室隔离）:"
        while IFS= read -r h; do emit "         ${h}"; done <<< "${hits}"
    fi
}

# ============================================================================
# 夹具解析
# ============================================================================

# tests/integration/test-cases 下的夹具
fixture() { echo "${TEST_CASES_DIR}/$1"; }

# test-config.yaml 中引用的真实数据夹具（非源码），默认在 data/fixtures/
legacy_fixture() {
    local name="$1" d
    for d in "${IMEWL_FIXTURE_DIR:-}" \
             "${REPO_ROOT}/data/fixtures" \
             "${REPO_ROOT}/src/ImeWlConverterCoreTest/Test" \
             "${REPO_ROOT}/tests/data" \
             "${REPO_ROOT}/tests/fixtures" \
             "${REFERENCE_REPO}/src/ImeWlConverterCoreTest/Test"; do
        if [[ -n "${d}" && -f "${d}/${name}" ]]; then
            echo "${d}/${name}"
            return 0
        fi
    done
    return 1
}

skip_case() {
    SKIP_CASES=$((SKIP_CASES + 1))
    emit "  [SKIP] $1 — $2"
    print_debug "  [SKIP] $1 — $2" >&2
}

# ============================================================================
# 单用例执行与比较
# ============================================================================

# invoke <workdir> <stdout> <stderr> <exit-file> <cmd...>
invoke() {
    local dir="$1" out="$2" err="$3" exit_file="$4"
    shift 4
    local rc=0
    if [[ -n "${TIMEOUT_BIN}" ]]; then
        ( cd "${dir}" && "${TIMEOUT_BIN}" "${RUN_TIMEOUT}s" "$@" ) >"${out}" 2>"${err}" || rc=$?
    else
        ( cd "${dir}" && "$@" ) >"${out}" 2>"${err}" || rc=$?
    fi
    echo "${rc}" > "${exit_file}"
}

# 规范化已知随机字段，避免误报（与 tests/integration/lib/test-helpers.sh 的 mspy 处理一致）
NORMALIZE=""
normalize_output() {
    local src="$1" dst="$2" tag="$3"
    case "${tag}" in
        mspy-guid)
            sed 's/<ns1:DictionaryGUID>{.*}<\/ns1:DictionaryGUID>/<ns1:DictionaryGUID>{FIXED-GUID}<\/ns1:DictionaryGUID>/g' "${src}" > "${dst}" ;;
        win10mspyss-ts)
            cp "${src}" "${dst}"
            # 头部 4 字节时间戳（0-based 偏移 20..23）每次导出不同
            if [[ $(wc -c < "${dst}") -ge 24 ]]; then
                dd if=/dev/zero of="${dst}" bs=1 seek=20 count=4 conv=notrunc status=none 2>/dev/null || true
            fi ;;
        mschxudp-ts)
            cp "${src}" "${dst}"
            # mschxudp 头 0x20..23 为当前 Unix 秒、每条记录 +0x0C 为当前秒减 2000 纪元；
            # 参考与 Rust 先后执行跨秒时值可能差 1，按值范围掩码这两类时间戳。
            python3 - "${dst}" <<'PY' || true
import struct, sys, time
p = sys.argv[1]
data = bytearray(open(p, "rb").read())
now, epoch = int(time.time()), 946684800
for i in range(len(data) - 3):
    v = struct.unpack_from("<I", data, i)[0]
    if now - 30 <= v <= now + 30 or now - epoch - 30 <= v <= now - epoch + 30:
        data[i:i + 4] = b"\x00\x00\x00\x00"
open(p, "wb").write(data)
PY
            ;;
        *)
            cp "${src}" "${dst}" ;;
    esac
}

canonical_json() {
    jq -S . "$1" 2>/dev/null || echo "<invalid-json>"
}

extract_counts() {
    local f="$1"
    if jq -e '.result' "${f}" >/dev/null 2>&1; then
        jq -r '"imported=\(.result.imported) filtered=\(.result.filtered) exported=\(.result.exported)"' "${f}"
    elif grep -q '转换完成: 导入' "${f}"; then
        sed -n 's/.*转换完成: 导入 \([0-9]*\) 条, 过滤 \([0-9]*\) 条, 导出 \([0-9]*\) 条.*/imported=\1 filtered=\2 exported=\3/p' "${f}" | head -1
    else
        echo "n/a"
    fi
}

has_json_flag() {
    local a
    for a in "$@"; do [[ "${a}" == "--json" ]] && return 0; done
    return 1
}

# 记录一处差异维度
record_dim() {
    local name="$1" dim="$2" cmd="$3" ref_dir="$4" rust_dir="$5"
    DIFF_DIMS=$((DIFF_DIMS + 1))
    emit "  [DIFF] ${name} — ${dim}"
    emit "         命令: ${cmd}"
    emit "         工件: ${ref_dir} | ${rust_dir}"
    case "${dim}" in
        stdout字节)
            diff -u --label "参考 stdout" "${ref_dir}/stdout" --label "Rust stdout" "${rust_dir}/stdout" 2>/dev/null | head -14 | sed 's/^/         /' >> "${REPORT_FILE}" || true ;;
        stderr字节)
            diff -u --label "参考 stderr" "${ref_dir}/stderr" --label "Rust stderr" "${rust_dir}/stderr" 2>/dev/null | head -14 | sed 's/^/         /' >> "${REPORT_FILE}" || true ;;
        --json结构)
            diff -u --label "参考 JSON" "${ref_dir}/json.norm" --label "Rust JSON" "${rust_dir}/json.norm" 2>/dev/null | head -14 | sed 's/^/         /' >> "${REPORT_FILE}" || true ;;
        导出产物字节)
            cmp -l "${ref_dir}/out.norm" "${rust_dir}/out.norm" 2>/dev/null | head -8 | sed 's/^/         /' >> "${REPORT_FILE}" || true ;;
    esac
}

# run_case <name> <argv...>；argv 中 -O 使用相对路径，两侧 cwd 各自独立
run_case() {
    local name="$1"
    shift
    local argv=("$@")
    local case_dir="${WORK_DIR}/cases/${name}"
    local ref_dir="${case_dir}/ref" rust_dir="${case_dir}/rust"
    mkdir -p "${ref_dir}" "${rust_dir}"

    TOTAL=$((TOTAL + 1))
    print_debug "[${TOTAL}] ${name}" >&2

    invoke "${ref_dir}" "${ref_dir}/stdout" "${ref_dir}/stderr" "${ref_dir}/exit" "${REF_RUN[@]}" "${argv[@]}"
    invoke "${rust_dir}" "${rust_dir}/stdout" "${rust_dir}/stderr" "${rust_dir}/exit" "${RUST_RUN[@]}" "${argv[@]}"

    local cmd_display="${argv[*]}"
    local before=${DIFF_DIMS}

    # 1) 退出码
    if ! cmp -s "${ref_dir}/exit" "${rust_dir}/exit"; then
        record_dim "${name}" "退出码 (参考=$(cat "${ref_dir}/exit") Rust=$(cat "${rust_dir}/exit"))" "${cmd_display}" "${ref_dir}" "${rust_dir}"
    fi
    # 2) stdout / stderr 字节
    cmp -s "${ref_dir}/stdout" "${rust_dir}/stdout" || record_dim "${name}" "stdout字节" "${cmd_display}" "${ref_dir}" "${rust_dir}"
    cmp -s "${ref_dir}/stderr" "${rust_dir}/stderr" || record_dim "${name}" "stderr字节" "${cmd_display}" "${ref_dir}" "${rust_dir}"
    # 3) --json 结构（键顺序/空白归一化后比较）
    if has_json_flag "${argv[@]}"; then
        canonical_json "${ref_dir}/stdout" > "${ref_dir}/json.norm"
        canonical_json "${rust_dir}/stdout" > "${rust_dir}/json.norm"
        cmp -s "${ref_dir}/json.norm" "${rust_dir}/json.norm" || record_dim "${name}" "--json结构" "${cmd_display}" "${ref_dir}" "${rust_dir}"
    fi
    # 4) 导入/过滤/导出计数
    local ref_counts rust_counts
    ref_counts="$(extract_counts "${ref_dir}/stdout")"
    rust_counts="$(extract_counts "${rust_dir}/stdout")"
    [[ "${ref_counts}" == "${rust_counts}" ]] || \
        record_dim "${name}" "导入/导出计数 (参考: ${ref_counts} | Rust: ${rust_counts})" "${cmd_display}" "${ref_dir}" "${rust_dir}"
    # 5) 导出产物字节
    if [[ -f "${ref_dir}/out.bin" || -f "${rust_dir}/out.bin" ]]; then
        if [[ -f "${ref_dir}/out.bin" && -f "${rust_dir}/out.bin" ]]; then
            normalize_output "${ref_dir}/out.bin" "${ref_dir}/out.norm" "${NORMALIZE}"
            normalize_output "${rust_dir}/out.bin" "${rust_dir}/out.norm" "${NORMALIZE}"
            cmp -s "${ref_dir}/out.norm" "${rust_dir}/out.norm" || \
                record_dim "${name}" "导出产物字节 (规范化=${NORMALIZE:-无})" "${cmd_display}" "${ref_dir}" "${rust_dir}"
        else
            record_dim "${name}" "导出产物存在性" "${cmd_display}" "${ref_dir}" "${rust_dir}"
        fi
    fi

    if [[ ${DIFF_DIMS} -eq ${before} ]]; then
        PASS_CASES=$((PASS_CASES + 1))
        emit "  [PASS] ${name}"
    else
        DIFF_CASES=$((DIFF_CASES + 1))
        print_error "[${TOTAL}] ${name} 存在差异" >&2
    fi
}

# ============================================================================
# 用例集合 1：CLI 契约、退出码、格式清单排序
# ============================================================================

run_contract_cases() {
    section "1. CLI 契约 / 退出码 / 格式清单排序（58 导入 · 51 导出 · sort_order）"
    local CSV MISSING
    CSV="$(fixture 2-exports/source/source-data-csv.txt)"
    MISSING="${WORK_DIR}/no-such-file.txt"
    local SPEC="213',nyyy"

    run_case "c01-list-formats-json" --list-formats --json
    run_case "c02-list-formats-human" --list-formats
    run_case "c03-help" --help
    run_case "c04-success-human" -i self -o sgpy -F "${SPEC}" -O out.bin "${CSV}"
    run_case "c05-success-json" --json -i self -o sgpy -F "${SPEC}" -O out.bin "${CSV}"
    run_case "c06-err-unknown-format" --json -i no-such-format -o self -O out.bin "${CSV}"
    run_case "c07-err-missing-option" --json -o self -O out.bin "${CSV}"
    run_case "c08-err-input-not-found" --json -i self -o self -F "${SPEC}" -O out.bin "${MISSING}"
    run_case "c09-err-invalid-filter" --json -i self -o self -F "${SPEC}" -f "len:abc-10" -O out.bin "${CSV}"
    run_case "c10-err-invalid-rank" --json -i self -o self -F "${SPEC}" -r baidu -O out.bin "${CSV}"
    run_case "c11-err-invalid-shuangpin" --json -i self -o gboard -F "${SPEC}" --shuangpin bogus -O out.bin "${CSV}"
    run_case "c12-err-invalid-spec" --json -i self -o self -F "bogus-spec" -O out.bin "${CSV}"
    run_case "c13-legacy-colon-args" -i:scel -o:self "${CSV}"
    run_case "c14-partial-failure" --json -i self -o self -F "${SPEC}" -O out.bin "${CSV}" "${MISSING}"
    run_case "c15-json-verbose" --json --verbose -i self -o self -F "${SPEC}" -O out.bin "${CSV}"
}

# ============================================================================
# 用例集合 2：全导出格式矩阵（从参考 CLI --list-formats --json 动态推导）
# ============================================================================

run_export_matrix() {
    section "2. 全导出格式矩阵（self CSV → 全部 exportFormats，含二进制/目录型）"
    local CSV SPEC list id
    CSV="$(fixture 2-exports/source/source-data-csv.txt)"
    SPEC="213',nyyy"
    list="$("${REF_RUN[@]}" --list-formats --json 2>/dev/null)"
    local -a ids=()
    while IFS= read -r id; do [[ -n "${id}" ]] && ids+=("${id}"); done < <(echo "${list}" | jq -r '.exportFormats[].id')
    emit "  # 从参考 --list-formats --json 推导出 ${#ids[@]} 种导出格式"
    for id in "${ids[@]}"; do
        local -a extra=()
        [[ "${id}" == "scel" ]] && extra+=(--dict-id 123456)   # 避免随机 dict-id
        case "${id}" in
            mspy)          NORMALIZE=mspy-guid       run_case "e-${id}" -i self -o "${id}" -F "${SPEC}" -O out.bin "${extra[@]}" "${CSV}" ;;
            win10mspyss)   NORMALIZE=win10mspyss-ts  run_case "e-${id}" -i self -o "${id}" -F "${SPEC}" -O out.bin "${extra[@]}" "${CSV}" ;;
            win10mspy|win10mswb) NORMALIZE=mschxudp-ts run_case "e-${id}" -i self -o "${id}" -F "${SPEC}" -O out.bin "${extra[@]}" "${CSV}" ;;
            *)                                         run_case "e-${id}" -i self -o "${id}" -F "${SPEC}" -O out.bin "${extra[@]}" "${CSV}" ;;
        esac
    done
}

# ============================================================================
# 用例集合 3：导入格式矩阵（已有夹具 → self CSV）
# ============================================================================

# import_case <name> <format> <legacy-fixture-name> [extra-args...]
import_case() {
    local name="$1" fmt="$2" fname="$3"
    shift 3
    local f
    if ! f="$(legacy_fixture "${fname}")"; then
        skip_case "${name}" "缺少夹具 ${fname}（可设置 IMEWL_FIXTURE_DIR）"
        return 0
    fi
    run_case "${name}" -i "${fmt}" -o self -F "213 ,nyyy" -O out.bin "$@" "${f}"
}

run_import_matrix() {
    section "3. 导入格式矩阵（已有数据夹具 → self CSV，覆盖编码/二进制/文本）"
    import_case "i-scel"        scel        '唐诗300首【官方推荐】.scel'
    import_case "i-qpyd"        qpyd        '成语.qpyd'
    import_case "i-qcel"        qcel        '星际战甲.qcel'
    import_case "i-qqpy"        qqpy        'QQPinyin.txt'
    import_case "i-qqpye"       qqpye       'QQPinyin_English.txt'
    import_case "i-rime"        rime        'luna_pinyin_export.txt'
    import_case "i-word"        word        '纯汉字.txt'
    import_case "i-bdict"       bdict       'movie.bdict'
    import_case "i-bdict-travel" bdict      'travel.bdict'
    import_case "i-bdict-site"  bdict       '百度官网.bdict'
    import_case "i-gbk"         word        'gbk-word.txt'
    import_case "i-utf8nobom"   word        'utf8nobom-word.txt'
    import_case "i-gbzy"        word        'gbzy.txt'
    import_case "i-u8nobomzy"   word        'u8nobomzy.txt'
    import_case "i-ld2-i"       ld2         'i.ld2'
    import_case "i-ld2-g"       ld2         'g.ld2'
    import_case "i-sgpybin"     sgpybin     '搜狗备份.bin'
    import_case "i-bdpybin"     bdpybin     '百度拼音备份.bin'
    import_case "i-mspy"        mspy        '微软拼音.dctx'
    import_case "i-uwl"         uwl         '华宇紫光economics.uwl'
    import_case "i-bcd"         bcd         '记者必备.bcd'
    import_case "i-jdmb"        jdmb        '极点五笔.mb'
    import_case "i-rimedb"      rimedb      'rime_luna_pinyin_export.txt'
    import_case "i-gboard"      gboard      'GBoard_dictionary.txt'
    import_case "i-gboardbin"   gboardbin   'gboard_user_dict.dict'
    import_case "i-win10mspyss" win10mspyss 'Win10拼音自学习_ChsPinyinUDL.dat'
    import_case "i-win10mswb"   win10mswb   '微软五笔UserDefinedPhrase.dat'
    import_case "i-jd"          jd          '极点五笔_freeime_user.txt'
    import_case "i-qqdy"        qqdy        'qqpinyin-自定义短语.ini'
    import_case "i-qqwb"        qqwb        'qqwubi-自定义短语.ini'
}

# ============================================================================
# 用例集合 4：代表性选项（过滤 / 编码 / 双拼 / 排序 / JSON / 词频 / 码表）
# ============================================================================

run_option_cases() {
    section "4. 代表性选项（过滤 · 编码 · 双拼 · 字段顺序 · JSON · 词频 · 编码类型 · 码表 · 元数据）"
    local CSV MOCK WORDLIST T06 SPEC_MOCK SPEC_CSV MISSING ARRAY30
    CSV="$(fixture 2-exports/source/source-data-csv.txt)"
    MOCK="$(fixture 3-advanced/source/mock-data.csv)"
    WORDLIST="$(fixture 4-regression/source/word-list.txt)"
    T06="$(fixture 1-imports/expected/t06-rime-to-csv.expected)"
    SPEC_MOCK="213 ,nyyy"
    SPEC_CSV="213',nyyy"
    MISSING="${WORK_DIR}/no-such-file.txt"

    # --- 过滤（对齐 3-advanced 套件与 docs/MIGRATION.md 示例） ---
    run_case "o01-filter-len" -i self -o self -F "${SPEC_MOCK}" -f "len:2-9999" -O out.bin "${MOCK}"
    run_case "o02-filter-rank" -i self -o self -F "${SPEC_MOCK}" -f "rank:8-9999" -O out.bin "${MOCK}"
    run_case "o03-filter-long" -i self -o self -F "${SPEC_MOCK}" -f "len:1-4" -O out.bin "${MOCK}"
    run_case "o04-filter-combo" -i self -o self -F "${SPEC_MOCK}" \
        -f "len:1-100|rank:2-9999|rm:eng|rm:num|rm:space|rm:pun" -O out.bin "${MOCK}"
    run_case "o05-filter-json" --json -i self -o self -F "${SPEC_MOCK}" -f "rank:8-9999" -O out.bin "${MOCK}"

    # --- 编码（GBK / UTF-8 无 BOM / UTF-16LE，沿用 1-imports 与 TEST-MATRIX 夹具） ---
    local enc_fixture f
    for enc_fixture in gbk-word.txt utf8nobom-word.txt gbzy.txt u8nobomzy.txt; do
        if f="$(legacy_fixture "${enc_fixture}")"; then
            run_case "o10-encoding-${enc_fixture%.*}" -i word -o self -F "${SPEC_MOCK}" -O out.bin "${f}"
        else
            skip_case "o10-encoding-${enc_fixture%.*}" "缺少夹具 ${enc_fixture}"
        fi
    done
    if f="$(legacy_fixture 'QQPinyin.txt')"; then
        run_case "o14-encoding-utf16le" -i qqpy -o self -F "${SPEC_MOCK}" -O out.bin "${f}"
    else
        skip_case "o14-encoding-utf16le" "缺少夹具 QQPinyin.txt"
    fi

    # --- 双拼（全拼/小鹤/自然码/微软/中文表头名/非法方案） ---
    local sp
    for sp in full xiaohe ziranma microsoft ms abc ziguang pyjj xingkong daniu xiaolang 微软双拼 bogus; do
        run_case "o20-shuangpin-${sp}" -i self -o gboard -F "${SPEC_MOCK}" --shuangpin "${sp}" -O out.bin "${MOCK}"
    done

    # --- 排序/字段顺序（CLI 无 --sort；覆盖 --list-formats 的 sort_order 与 self spec 顺序） ---
    run_case "o30-sort-format-list" --list-formats --json
    run_case "o31-spec-alt-order" -i self -o self -F "123 ,nyyy" -O out.bin "${T06}"
    run_case "o32-spec-rank-hidden" -i self -o self -F "213 ,nny" -O out.bin "${MOCK}"
    run_case "o33-json-list-verbose" --json --verbose --list-formats

    # --- 编码类型 / 词频 / 双拼冲突 / 自定义码表 ---
    run_case "o40-code-type-wubi" -i word -o self -F "${SPEC_MOCK}" -t wubi -O out.bin "${WORDLIST}"
    run_case "o41-rank-fixed" -i self -o self -F "${SPEC_MOCK}" -r 100 -O out.bin "${MOCK}"
    run_case "o42-shuangpin-conflict" --json -i word -o self -F "${SPEC_MOCK}" \
        -t wubi --shuangpin xiaohe -O out.bin "${WORDLIST}"
    if ARRAY30="$(legacy_fixture 'array30.txt')"; then
        run_case "o43-custom-code-array30" -i self -o self -F "${SPEC_CSV}" \
            -c "${ARRAY30}" -m "code_e2=p11+p12+p21+p22,code_e3=p11+p21+p31+p32,code_a4=p11+p21+p31+n11" \
            -O out.bin "${CSV}"
    else
        skip_case "o43-custom-code-array30" "缺少夹具 array30.txt"
    fi

    # --- 多输入 / 合并 / 部分失败 / 元数据选项 ---
    run_case "o50-merge-two-inputs" --json -i self -o self -F "${SPEC_MOCK}" -O out.bin "${MOCK}" "${T06}"
    run_case "o51-partial-failure" --json -i self -o self -F "${SPEC_MOCK}" -O out.bin "${MOCK}" "${MISSING}"
    run_case "o52-scel-metadata" -i self -o scel -F "${SPEC_CSV}" \
        --dict-id 123456 --dict-name "差分校验" --dict-category "测试" --dict-description "净室差分" -O out.bin "${CSV}"
    run_case "o53-expected-csv-as-input" -i self -o rime -F "${SPEC_MOCK}" -O out.bin "${T06}"
}

# ============================================================================
# 报告
# ============================================================================

finish() {
    emit ""
    emit "============================================================"
    emit "汇总"
    emit "============================================================"
    emit "用例总数: ${TOTAL}    通过: ${PASS_CASES}    存在差异: ${DIFF_CASES}    跳过: ${SKIP_CASES}"
    emit "差异维度数: ${DIFF_DIMS}"
    emit "比较维度: 退出码 / stdout 字节 / stderr 字节 / --json 结构 / 导入·过滤·导出计数 / 导出产物字节"
    if [[ "${ISOLATION_OK}" != "true" ]]; then
        emit "隔离核查: 失败"
    else
        emit "隔离核查: 通过（常规构建/测试/CI 不引用本脚本）"
    fi
    if [[ ${DIFF_DIMS} -eq 0 && "${ISOLATION_OK}" == "true" ]]; then
        emit ""
        emit "✓ 0 差异：参考 CLI 与 Rust CLI 全部可观察行为一致"
    else
        emit ""
        emit "✗ 共 ${DIFF_DIMS} 处差异（涉及 ${DIFF_CASES} 个用例），请逐一排查"
    fi

    cat "${REPORT_FILE}"
    if [[ -n "${REPORT_PATH}" ]]; then
        mkdir -p "$(dirname "${REPORT_PATH}")"
        cp "${REPORT_FILE}" "${REPORT_PATH}"
        print_info "报告已写入: ${REPORT_PATH}" >&2
    fi
    if [[ "${KEEP_ARTIFACTS}" == "true" ]]; then
        print_info "工件保留于: ${WORK_DIR}" >&2
    else
        rm -rf "${WORK_DIR}"
    fi

    if [[ ${DIFF_DIMS} -eq 0 && "${ISOLATION_OK}" == "true" ]]; then
        print_success "0 差异：参考 CLI 与 Rust CLI 全部可观察行为一致" >&2
        exit 0
    fi
    print_error "发现 ${DIFF_DIMS} 处差异" >&2
    exit 1
}

main() {
    parse_arguments "$@"
    setup
    emit "============================================================"
    emit "外部参考 CLI 差分校验报告"
    emit "============================================================"
    emit "时间: $(date '+%Y-%m-%d %H:%M:%S')"
    emit "参考仓库(只读): ${REFERENCE_REPO}"
    emit "参考 CLI: ${REF_RUN[*]}"
    emit "Rust CLI: ${RUST_RUN[*]}"
    emit "夹具目录: ${TEST_CASES_DIR}"
    emit "单用例超时: ${RUN_TIMEOUT}s    导出矩阵: $([[ "${NO_MATRIX}" == "true" ]] && echo 跳过 || echo 启用)"

    run_contract_cases
    run_option_cases
    if [[ "${NO_MATRIX}" != "true" ]]; then
        run_export_matrix
        run_import_matrix
    fi
    verify_isolation
    finish
}

if [[ "${BASH_SOURCE[0]}" == "${0}" ]]; then
    main "$@"
fi

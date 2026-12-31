#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
# Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
# Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
# See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
# ============================================================================
# Slint GUI 跨平台冒烟脚本（OpenSpec 变更 rewrite-in-rust 任务 6.8）
# ============================================================================
# 用途：替代旧 WinForms UIAutomation 冒烟脚本，对统一 Slint GUI
#       （imewlconverter-gui）做可在三平台执行的启动/分流/委托/版本冒烟。
#
# 覆盖（可自动化的部分）：
#   [构建] C1  cargo build -p imewl-gui 构建 GUI 二进制
#   [无头] C2  GUI 产物存在且可执行
#   [无头] C3  版本一致性：构建注入版本 / GUI --version / CLI --version
#   [无头] C4  Slint 状态模型与 UI 桥接的无头/可注入检查（cargo test -p imewl-gui）
#   [显示] C5  无参数启动：进入 Slint 事件循环（DG-R9.c）
#   [分流] C6  带参数分流：不进入事件循环、退出码与 CLI 一致（DG-R9.a/c，无需显示环境）
#   [分流] C7  命令行委托：--version/--help/--list-formats 的 stdout/stderr/
#              退出码与独立 imewlconverter 二进制逐字节一致（DG-R9.b，无需显示环境）
#
# 不覆盖（明确标注，由人工清单核对）：
#   主窗口控件、格式下拉展示、文件/保存对话框、拖放、配置对话框、进度/取消、
#   关于对话框版本（DG-R10.e / DG-S20）、WeType 写入流程等交互，
#   见 docs/gui-checklist.md 的「人工 + 冒烟脚本」条目与 36 个锚点。
#   本脚本对主窗口只做无头状态模型检查，不实例化窗口、不发送真实鼠标键盘。
#
# 无显示环境策略：Linux 上若 DISPLAY 与 WAYLAND_DISPLAY 均未设置，[显示] C5 无参数
#   窗口启动检查 SKIP 并打印明确原因，绝不把 SKIP 记为 PASS；C6/C7 命令行委托冒烟
#   不实例化窗口，在无显示环境照常执行。退出码 0 仅表示「无 FAIL」。
#   Windows/macOS 默认按原生桌面会话处理，不需要 DISPLAY/Wayland；CI 若确认
#   会话不可创建窗口，可用 --headless 强制跳过 C5（C6/C7 仍会执行）。
#
# 用法：
#   bash scripts/gui-smoke.sh [选项]
#   ./scripts/gui-smoke.sh --help
#
# 选项：
#   --release         构建并使用 target/release 产物（默认 debug）
#   --skip-build      不执行 cargo build，直接使用已有 GUI 二进制
#   --no-tests        跳过 C4 的 cargo test -p imewl-gui
#   --gui-bin <path>  指定 GUI 二进制路径（覆盖默认查找路径）
#   --cli-bin <path>  指定 CLI 二进制路径（覆盖默认查找路径）
#   --timeout <sec>   子进程单次运行超时秒数（默认 8，作用于 C3/C5/C6/C7）
#   --headless        强制按「无显示环境」处理（[显示] 检查全部 SKIP）
#   --display         强制按「有显示环境」处理（例如 Xvfb / 软件渲染后端）
#   -h, --help        显示本帮助
#
# 环境变量：
#   IMEWL_GUI_BIN            GUI 二进制路径（同 --gui-bin，优先级低于 --gui-bin）
#   IMEWL_CLI                CLI 二进制路径（同 --cli-bin，与集成测试约定一致）
#   IMEWL_VERSION            构建注入版本基准（缺省读 cargo build/*/output）
#   IMEWL_GUI_SMOKE_BACKEND  设置 SLINT_BACKEND（如 winit-software / testing）
#                            供无头 CI 用可注入后端启动；不改变 SKIP 判定
#   NO_COLOR=1               关闭彩色状态输出
#
# 前置条件：bash、cargo（Rust workspace）、coreutils 基础命令；[显示] C5 窗口启动
#   检查另需桌面会话（Linux 为 X11/Wayland，可配合 xvfb-run，见 docs/gui-smoke.md）。
#
# 调用：既支持本地手动执行，也接入 CI（build-windows / build-linux / build-macos）
#   与 Release（package-* 打包后产物冒烟）；进入 make 默认依赖与否由 Makefile 决定。
#
# 退出码：0=无 FAIL（允许 SKIP，但不代表冒烟通过）；1=存在 FAIL；2=参数/环境错误。
# ============================================================================

set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

usage() {
    sed -n '2,/^set -uo pipefail/p' "${BASH_SOURCE[0]}" | sed '$d; s/^# \{0,1\}//'
}

# ---- 输出助手 -------------------------------------------------------------
if [ -n "${NO_COLOR:-}" ]; then
    c_pass=''; c_skip=''; c_fail=''; c_note=''; c_off=''
else
    c_pass='\033[32m'; c_skip='\033[33m'; c_fail='\033[31m'; c_note='\033[36m'; c_off='\033[0m'
fi

PASS=0; SKIP=0; FAIL=0; NOTE=0
report() {
    local kind="$1" label="$2" msg="$3" color
    case "$kind" in
        PASS) color="$c_pass"; PASS=$((PASS + 1)) ;;
        SKIP) color="$c_skip"; SKIP=$((SKIP + 1)) ;;
        FAIL) color="$c_fail"; FAIL=$((FAIL + 1)) ;;
        *)    color="$c_note"; NOTE=$((NOTE + 1)) ;;
    esac
    printf "${color}%-4s${c_off} %-52s %s\n" "$kind" "$label" "$msg"
}
pass() { report PASS "$1" "$2"; }
skip() { report SKIP "$1" "$2"; }
fail() { report FAIL "$1" "$2"; }
note() { report NOTE "$1" "$2"; }

die() { echo "错误: $1" >&2; exit 2; }

# ---- 参数解析 -------------------------------------------------------------
PROFILE=debug
SKIP_BUILD=false
RUN_TESTS=true
FORCE_HEADLESS=false
FORCE_DISPLAY=false
GUI_BIN=""
CLI_BIN=""
TIMEOUT=8

while [ "$#" -gt 0 ]; do
    case "$1" in
        --release)      PROFILE=release ;;
        --skip-build)   SKIP_BUILD=true ;;
        --no-tests)     RUN_TESTS=false ;;
        --gui-bin)      [ "$#" -ge 2 ] || die "--gui-bin 需要参数"; GUI_BIN="$2"; shift ;;
        --cli-bin)      [ "$#" -ge 2 ] || die "--cli-bin 需要参数"; CLI_BIN="$2"; shift ;;
        --timeout)      [ "$#" -ge 2 ] || die "--timeout 需要参数"
                        [[ "$2" =~ ^[1-9][0-9]*$ ]] || die "--timeout 必须是正整数秒"; TIMEOUT="$2"; shift ;;
        --headless)     FORCE_HEADLESS=true ;;
        --display)      FORCE_DISPLAY=true ;;
        -h|--help)      usage; exit 0 ;;
        *)              die "未知参数: $1（用 --help 查看用法）" ;;
    esac
    shift
done

[ "$FORCE_HEADLESS" = true ] && [ "$FORCE_DISPLAY" = true ] && die "--headless 与 --display 不能同时指定"

case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*|Windows_NT) EXE_SUFFIX=.exe; PLATFORM=windows ;;
    Darwin)                          EXE_SUFFIX='';    PLATFORM=macos ;;
    Linux)                           EXE_SUFFIX='';    PLATFORM=linux ;;
    *)                               EXE_SUFFIX='';    PLATFORM=unknown ;;
esac

GUI_BIN="${GUI_BIN:-${IMEWL_GUI_BIN:-${REPO_ROOT}/target/${PROFILE}/imewlconverter-gui${EXE_SUFFIX}}}"
CLI_BIN="${CLI_BIN:-${IMEWL_CLI:-${REPO_ROOT}/target/${PROFILE}/imewlconverter${EXE_SUFFIX}}}"
BUILD_DIR="${REPO_ROOT}/target/${PROFILE}"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# ---- 显示环境检测 ---------------------------------------------------------
DISPLAY_AVAILABLE=false
DISPLAY_REASON=""
if [ "$FORCE_HEADLESS" = true ]; then
    DISPLAY_REASON="--headless 强制按无显示环境处理"
elif [ "$FORCE_DISPLAY" = true ]; then
    DISPLAY_AVAILABLE=true
    DISPLAY_REASON="--display 强制按有显示环境处理"
elif [ "$PLATFORM" = linux ]; then
    if [ -n "${DISPLAY:-}" ] || [ -n "${WAYLAND_DISPLAY:-}" ]; then
        DISPLAY_AVAILABLE=true
        DISPLAY_REASON="DISPLAY=${DISPLAY:-<未设置>} / WAYLAND_DISPLAY=${WAYLAND_DISPLAY:-<未设置>}"
    else
        DISPLAY_REASON="未设置 DISPLAY 且未设置 WAYLAND_DISPLAY（XDG_SESSION_TYPE=${XDG_SESSION_TYPE:-<未设置>}）"
    fi
elif [ "$PLATFORM" = macos ] || [ "$PLATFORM" = windows ]; then
    DISPLAY_AVAILABLE=true
    DISPLAY_REASON="${PLATFORM} 原生桌面会话（无需 DISPLAY/Wayland）"
else
    DISPLAY_REASON="未知平台 $(uname -s)，保守按无显示环境处理"
fi

echo "GUI 冒烟（任务 6.8）: profile=${PROFILE}, platform=${PLATFORM}, timeout=${TIMEOUT}s"
echo "显示环境: ${DISPLAY_AVAILABLE}（${DISPLAY_REASON}）"
echo "GUI 二进制: ${GUI_BIN}"
echo "CLI 二进制: ${CLI_BIN}"
[ -n "${IMEWL_GUI_SMOKE_BACKEND:-}" ] && echo "SLINT_BACKEND: ${IMEWL_GUI_SMOKE_BACKEND}（仅用于启动检查）"
echo "----"

# ---- 进程执行助手（不依赖 macOS 缺失的 timeout 命令） ----------------------
# 用法: run_with_timeout <秒> <out> <err> <命令...>；返回命令退出码，超时返回 124
run_with_timeout() {
    local secs="$1" out="$2" err="$3"; shift 3
    "$@" >"$out" 2>"$err" &
    local pid=$! i=0 rc=0
    while kill -0 "$pid" 2>/dev/null && [ "$i" -lt "$secs" ]; do
        sleep 1
        i=$((i + 1))
    done
    if kill -0 "$pid" 2>/dev/null; then
        kill -TERM "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
        return 124
    fi
    wait "$pid" || rc=$?
    return "$rc"
}

launch_env() {
    if [ -n "${IMEWL_GUI_SMOKE_BACKEND:-}" ]; then
        SLINT_BACKEND="${IMEWL_GUI_SMOKE_BACKEND}" "$@"
    else
        "$@"
    fi
}

# 从 --version 输出中提取版本串（忽略程序名前缀）
extract_version() {
    tr ' ' '\n' <"$1" | grep -E '^[0-9]+\.[0-9]+\.[0-9]+(\.[0-9]+)?([-+][0-9A-Za-z.-]+)?$' | head -n 1
}

injected_version() {
    if [ -n "${IMEWL_VERSION:-}" ]; then
        printf '%s' "$IMEWL_VERSION"
        return
    fi
    local dir="$BUILD_DIR" output version
    # 显式指定 CLI 路径且其同级存在 cargo build 目录（如 target/<triple>/release）时，优先读该目录
    if [ -n "$CLI_BIN" ] && [ -d "$(dirname "$CLI_BIN")/build" ]; then
        dir="$(dirname "$CLI_BIN")"
    fi
    for output in "${dir}"/build/*/output; do
        [ -f "$output" ] || continue
        version="$(sed -n 's/^cargo:rustc-env=IMEWL_VERSION=//p' "$output" | head -n 1)"
        if [ -n "$version" ]; then
            printf '%s' "$version"
            return
        fi
    done
}

# ---- C1 构建 --------------------------------------------------------------
if [ "$SKIP_BUILD" = true ]; then
    skip "[构建] C1 cargo build -p imewl-gui" "--skip-build：复用已有产物"
else
    build_args=(build -p imewl-gui)
    [ "$PROFILE" = release ] && build_args=(build --release -p imewl-gui)
    if (cd "$REPO_ROOT" && cargo "${build_args[@]}") >"$TMP/build.out" 2>"$TMP/build.err"; then
        pass "[构建] C1 cargo build -p imewl-gui" "cargo ${build_args[*]} 成功"
    else
        fail "[构建] C1 cargo build -p imewl-gui" "构建失败，见 cargo 输出"; tail -n 15 "$TMP/build.err" >&2
    fi
fi

# ---- C2 产物 --------------------------------------------------------------
if [ -x "$GUI_BIN" ]; then
    pass "[无头] C2 GUI 产物可执行" "$GUI_BIN"
else
    fail "[无头] C2 GUI 产物可执行" "不存在或不可执行: $GUI_BIN"
fi

# ---- C3 版本一致性 --------------------------------------------------------
VERSION="$(injected_version)"
if [ -z "$VERSION" ]; then
    skip "[无头] C3 版本一致性" "无法确定注入版本（设置 IMEWL_VERSION 或先构建）"
else
    if [ -x "$GUI_BIN" ]; then
        run_with_timeout "$TIMEOUT" "$TMP/gui-ver.out" "$TMP/gui-ver.err" launch_env "$GUI_BIN" --version
        gui_ver_rc=$?
        GUI_VER="$(extract_version "$TMP/gui-ver.out")"
        if [ "$gui_ver_rc" -eq 0 ] && [ "$GUI_VER" = "$VERSION" ]; then
            pass "[无头] C3a 注入版本 == GUI --version" "$VERSION"
        else
            fail "[无头] C3a 注入版本 == GUI --version" "rc=$gui_ver_rc 注入='$VERSION' GUI='${GUI_VER:-<无版本输出>}'"
        fi
    else
        skip "[无头] C3a 注入版本 == GUI --version" "GUI 二进制不可用"
    fi
    if [ -x "$CLI_BIN" ]; then
        run_with_timeout "$TIMEOUT" "$TMP/cli-ver.out" "$TMP/cli-ver.err" "$CLI_BIN" --version
        cli_ver_rc=$?
        CLI_VER="$(extract_version "$TMP/cli-ver.out")"
        if [ "$cli_ver_rc" -eq 0 ] && [ "$CLI_VER" = "$VERSION" ]; then
            pass "[无头] C3b 注入版本 == CLI --version" "$VERSION"
        else
            fail "[无头] C3b 注入版本 == CLI --version" "rc=$cli_ver_rc 注入='$VERSION' CLI='${CLI_VER:-<无版本输出>}'"
        fi
    else
        skip "[无头] C3b 注入版本 == CLI --version" "CLI 二进制不存在: $CLI_BIN（cargo build -p imewl-app 或 --cli-bin 指定）"
    fi
fi
note "[人工] 关于对话框版本" "DG-R10.e / DG-S20 由 docs/gui-checklist.md 人工清单核对，脚本只比构建注入与进程版本"

# ---- C4 无头状态模型/UI 桥接检查 ------------------------------------------
if [ "$RUN_TESTS" = false ]; then
    skip "[无头] C4 cargo test -p imewl-gui" "--no-tests：跳过"
elif (cd "$REPO_ROOT" && if [ "$PROFILE" = release ]; then cargo test --release -p imewl-gui; else cargo test -p imewl-gui; fi) >"$TMP/test.out" 2>"$TMP/test.err"; then
    pass "[无头] C4 cargo test -p imewl-gui" "状态模型/UI 桥接无头测试通过（不实例化窗口）"
else
    fail "[无头] C4 cargo test -p imewl-gui" "无头测试失败"; tail -n 15 "$TMP/test.err" >&2
fi
note "[人工] Slint 主窗口交互" "控件/下拉/对话框/拖放/保存/进度/取消按 docs/gui-checklist.md 逐锚点核对"

# ---- [显示] C5 无参数启动主窗口（需显示会话，否则显式 SKIP） ---------------
if [ "$DISPLAY_AVAILABLE" != true ]; then
    skip "[显示] C5 无参数启动主窗口" "SKIP：${DISPLAY_REASON}"
else
    run_with_timeout "$TIMEOUT" "$TMP/startup.out" "$TMP/startup.err" launch_env "$GUI_BIN"
    startup_rc=$?
    if [ "$startup_rc" -eq 124 ]; then
        pass "[显示] C5 无参数启动主窗口" "事件循环存活 ${TIMEOUT}s 后以 TERM 关闭；窗口标题/控件由人工清单 DG-R1 核对"
    else
        fail "[显示] C5 无参数启动主窗口" "无参数进程提前退出（rc=${startup_rc}），未进入 Slint 事件循环"
    fi
fi

# ---- [分流] C6/C7 带参数与命令行委托（不实例化窗口，无显示环境也执行） -----
if [ ! -x "$GUI_BIN" ]; then
    skip "[分流] C6 带参数分流与退出码" "GUI 二进制不可用: $GUI_BIN"
    skip "[分流] C7 命令行委托输出一致" "GUI 二进制不可用: $GUI_BIN"
elif [ ! -x "$CLI_BIN" ]; then
    skip "[分流] C6 带参数分流与退出码" "CLI 二进制不存在，无法对照退出码: $CLI_BIN"
    skip "[分流] C7 命令行委托输出一致" "CLI 二进制不存在: $CLI_BIN"
else
    # C6 带参数分流：不进入事件循环，且退出码与 CLI --version 一致
    run_with_timeout "$TIMEOUT" "$TMP/gui-rc.out" "$TMP/gui-rc.err" launch_env "$GUI_BIN" --version
    gui_rc=$?
    run_with_timeout "$TIMEOUT" "$TMP/cli-rc.out" "$TMP/cli-rc.err" "$CLI_BIN" --version
    cli_rc=$?
    if [ "$gui_rc" -ne 124 ] && [ "$gui_rc" -eq "$cli_rc" ]; then
        pass "[分流] C6 带参数分流与退出码" "GUI 带参数在超时前退出且 rc=${gui_rc} 与 CLI 一致（未进入事件循环，DG-R9.a/c）"
    else
        fail "[分流] C6 带参数分流与退出码" "GUI rc=${gui_rc}（124=疑似打开窗口/挂起）, CLI rc=${cli_rc}"
    fi

    # C7 命令行委托：stdout/stderr/退出码与独立 CLI 逐字节一致
    for arg_set in "--version" "--help" "--list-formats"; do
        run_with_timeout "$TIMEOUT" "$TMP/g.out" "$TMP/g.err" launch_env "$GUI_BIN" $arg_set
        g_rc=$?
        run_with_timeout "$TIMEOUT" "$TMP/c.out" "$TMP/c.err" "$CLI_BIN" $arg_set
        c_rc=$?
        if [ "$g_rc" -eq "$c_rc" ] && cmp -s "$TMP/g.out" "$TMP/c.out" && cmp -s "$TMP/g.err" "$TMP/c.err"; then
            pass "[分流] C7 委托 ${arg_set}" "stdout/stderr/rc 与 CLI 逐字节一致（DG-R9.b）"
        else
            fail "[分流] C7 委托 ${arg_set}" "不一致：GUI rc=${g_rc} CLI rc=${c_rc}；stdout/stderr 见 diff"
            diff -u "$TMP/c.out" "$TMP/g.out" | head -n 10 >&2 || true
            diff -u "$TMP/c.err" "$TMP/g.err" | head -n 10 >&2 || true
        fi
    done
    note "[人工] 完整转换委托" "DG-S19 的一次转换与 cli-baseline.sh 契约断言配合人工清单核对"
fi

# ---- 汇总 -----------------------------------------------------------------
echo "----"
echo "统计: PASS=${PASS} SKIP=${SKIP} FAIL=${FAIL} NOTE=${NOTE}"
if [ "$FAIL" -gt 0 ]; then
    echo "结论: 存在 FAIL，GUI 冒烟未通过"
    exit 1
elif [ "$DISPLAY_AVAILABLE" != true ]; then
    echo "结论: [显示] C5 无参数窗口启动检查 SKIP（${DISPLAY_REASON}）；SKIP 不等于通过，窗口启动冒烟未实际执行"
    echo "      （无头模式下 C6/C7 命令行委托冒烟已照常执行）请在有桌面会话的环境重跑，并按 docs/gui-checklist.md 人工清单核对"
    exit 0
else
    echo "结论: [显示] + [无头] 检查无 FAIL；主窗口交互仍须按 docs/gui-checklist.md 人工清单核对"
    exit 0
fi
